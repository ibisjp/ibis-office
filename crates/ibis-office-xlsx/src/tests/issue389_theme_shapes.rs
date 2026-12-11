// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389: a workbook's shapes and the shapes it inserts follow the colour scheme, as Excel's do. Test design `tasks/doc/test-design/issue-389.md` (the workbook's T2, T4,
//! T5, T7, T13, T15, T17 to T19). Office's colours: `test/editing/issue389-office-colours.tsv` (Excel 16 by COM, see `crate::shell::theme_shapes_probe`).
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::theme_shapes_probe as probe;
use ibis_doc_model::{Rgb, Shape};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue389_t2_theme_shapes_follow_the_scheme", t2),
        ("xlsx::issue389_t4_transforms_apply_to_the_new_colour", t4),
        ("xlsx::issue389_t5_switch_and_back", t5),
        ("xlsx::issue389_t7_inserted_shape_follows_the_scheme", t7),
        ("xlsx::issue389_t13_format_pane_colour_fields", t13),
        ("xlsx::issue389_t15_swatch_and_shape_agree", t15),
        ("xlsx::issue389_t17_every_entry_of_the_scheme", t17),
        ("xlsx::issue389_t18_undo_redo", t18),
        ("xlsx::issue389_t19_save_keeps_the_theme_reference", t19),
    ]
}

const FILE: &str = "test/editing/issue389-shapes.xlsx";

fn shapes(s: &mut Scenario) -> Vec<Shape> {
    s.with(|e, _| e.slide().shapes.clone())
}

fn scheme(s: &mut Scenario, id: &str) {
    s.update(|e, _, cx| e.apply_xlsx_theme_palette(id, cx));
}

fn agrees(s: &mut Scenario, office: &str) {
    let differences = probe::differences("xlsx", office, &shapes(s));
    assert!(differences.is_empty(), "{office}: {differences:#?}");
}

fn t2() {
    let mut s = Scenario::open(FILE);
    agrees(&mut s, "original");
    scheme(&mut s, "grayscale");
    agrees(&mut s, "Grayscale");
}

fn t4() {
    for (id, office) in &probe::SCHEMES[1..] {
        let mut s = Scenario::open(FILE);
        scheme(&mut s, id);
        agrees(&mut s, office);
    }
}

fn t5() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "office_2013_2022");
    agrees(&mut s, "Office 2013 - 2022");
    scheme(&mut s, "grayscale");
    scheme(&mut s, "office");
    agrees(&mut s, "original");
}

fn fill_and_line(shape: &Shape) -> (Rgb, Rgb) {
    let seen = probe::seen(shape);
    (seen.fill.expect("a fill"), seen.line.expect("a line"))
}

/// T7: a rectangle inserted on a new workbook has Excel's colours (accent 1, its line accent 1 shade 15 %) and follows Grayscale; saved, the drawing refers to accent 1.
fn t7() {
    let [new, gray] = probe::office_inserted("xlsx");
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Workbook, w, cx));
    let id = s.update(|e, _, cx| e.insert_sheet_shape("rect", cx));
    let shape = |s: &mut Scenario| s.with(move |e, _| e.slide().shape(id).cloned()).expect("the shape");
    assert_eq!(fill_and_line(&shape(&mut s)), new, "Excel's colours");
    scheme(&mut s, "grayscale");
    assert_eq!(fill_and_line(&shape(&mut s)), gray, "after Grayscale: Excel's");
    let path = s.save_as("issue389-t7.xlsx");
    let xml = probe::saved_part(&path, "xl/drawings/drawing1.xml");
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#), "the fill refers to accent 1: {xml}");
}

fn t13() {
    let mut s = Scenario::open(FILE);
    let id = shapes(&mut s).iter().find(|sh| probe::name(sh).is_some()).map(|sh| sh.id).expect("a shape");
    s.update(|e, _, _| e.set_selection(vec![id]));
    for id in [None, Some("grayscale"), Some("blue_warm")] {
        if let Some(id) = id {
            scheme(&mut s, id);
        }
        let theme = s.with(|e, _| e.current_theme_palette_colors().to_vec());
        let row = s.with(|e, _| crate::shell::shape_format_pane::field_theme_colors(e).to_vec());
        assert_eq!(row, theme, "{id:?}");
    }
}

fn t15() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    let s1 = shapes(&mut s).into_iter().find(|sh| probe::name(sh).as_deref() == Some("S1")).expect("S1");
    let row = s.with(|e, _| crate::shell::shape_format_pane::field_theme_colors(e));
    assert_eq!(probe::seen(&s1).fill, Some(row[4]));
}

fn t17() {
    let preset = crate::shell::theme_panel::THEME_PALETTES.iter().find(|p| p.id == "grayscale").expect("Grayscale");
    let mut s = Scenario::open(FILE);
    s.menu(preset.xlsx_command);
    agrees(&mut s, "Grayscale");
    drop(s);
    let mut s = Scenario::open(FILE);
    let item = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == preset.xlsx_command)).expect("the command search has the scheme");
    s.update(|e, w, cx| (item.handler.clone().unwrap())(e, w, cx));
    agrees(&mut s, "Grayscale");
}

fn t18() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    s.key("cmd-z");
    agrees(&mut s, "original");
    s.key("cmd-shift-z");
    agrees(&mut s, "Grayscale");
}

fn t19() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    let path = s.save_as("issue389-t19.xlsx");
    let xml = probe::saved_part(&path, "xl/drawings/drawing1.xml");
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#), "S1 keeps accent 1");
    assert!(xml.contains(r#"<a:srgbClr val="4472C4"/>"#), "S7 stays RGB");
    assert!(!xml.contains(r#"<a:srgbClr val="DDDDDD"/>"#), "no grey burnt in");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    agrees(&mut opened, "Grayscale");
}
