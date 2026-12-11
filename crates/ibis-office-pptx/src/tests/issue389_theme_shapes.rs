// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389: a presentation's shapes and the shapes it inserts follow the colour scheme, as PowerPoint's do. Test design `tasks/doc/test-design/issue-389.md` (the presentation's
//! T3 to T5, T8, T14, T15, T17 to T19, T21). Office's colours: `test/editing/issue389-office-colours.tsv` (PowerPoint 16 by COM, see `crate::shell::theme_shapes_probe`).
use ibis_doc_model::{EmuPoint, Rgb, Shape};

use crate::shell::scenario::Scenario;
use crate::shell::theme_shapes_probe as probe;
use super::SlideSteps;

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("pptx::issue389_t3_theme_shapes_follow_the_scheme", t3),
        ("pptx::issue389_t4_transforms_apply_to_the_new_colour", t4),
        ("pptx::issue389_t5_switch_and_back", t5),
        ("pptx::issue389_t8_inserted_shape_follows_the_scheme", t8),
        ("pptx::issue389_t14_format_pane_colour_fields", t14),
        ("pptx::issue389_t15_swatch_and_shape_agree", t15),
        ("pptx::issue389_t17_every_entry_of_the_scheme", t17),
        ("pptx::issue389_t18_undo_redo", t18),
        ("pptx::issue389_t19_save_keeps_the_theme_reference", t19),
        ("pptx::issue389_t21_thumbnails", t21),
    ]
}

const FILE: &str = "test/editing/issue389-shapes.pptx";

fn shapes(s: &mut Scenario) -> Vec<Shape> {
    s.with(|e, _| e.slide().shapes.clone())
}

fn scheme(s: &mut Scenario, id: &str) {
    s.update(|e, w, cx| e.apply_theme_palette(id, w, cx));
}

fn agrees(s: &mut Scenario, office: &str) {
    let differences = probe::differences("pptx", office, &shapes(s));
    assert!(differences.is_empty(), "{office}: {differences:#?}");
}

fn t3() {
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

/// A new presentation, as the menu makes it.
fn new_presentation() -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, w, cx| e.new_file(ibis_formats::Kind::Presentation, w, cx));
    s
}

/// 挿入 > 図形 > 四角形 dragged on the slide.
fn insert_rectangle(s: &mut Scenario) -> Shape {
    s.toolbar_menu("insert-shape", "shape.rect");
    let (a, b) = (s.at(EmuPoint::new(1_000_000, 1_000_000)), s.at(EmuPoint::new(3_000_000, 2_500_000)));
    s.drag(a, b);
    s.with(|e, _| e.selected_shapes()[0].clone())
}

fn fill_and_line(shape: &Shape) -> (Rgb, Rgb) {
    let seen = probe::seen(shape);
    (seen.fill.expect("a fill"), seen.line.expect("a line"))
}

/// T8: a rectangle inserted on a new presentation has PowerPoint's colours (accent 1, and accent 1 shade 15 % for the line) and follows Grayscale.
fn t8() {
    let [new, gray] = probe::office_inserted("pptx");
    let mut s = new_presentation();
    let shape = insert_rectangle(&mut s);
    assert_eq!(fill_and_line(&shape), new, "PowerPoint's colours");
    scheme(&mut s, "grayscale");
    let now = s.with(|e, _| e.slide().shape(shape.id).cloned()).expect("the shape");
    assert_eq!(fill_and_line(&now), gray, "after Grayscale: PowerPoint's");
    let path = s.save_as("issue389-t8.pptx");
    let xml = slide_xml(&path, 1);
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#) || xml.contains(r#"<a:fillRef idx="1"><a:schemeClr val="accent1"/>"#), "the fill refers to accent 1: {xml}");
}

fn slide_xml(path: &std::path::Path, n: usize) -> String {
    probe::saved_part(path, &format!("ppt/slides/slide{n}.xml"))
}

/// T14: the colour fields of the format pane show the presentation's theme in their first row, and follow the scheme.
fn t14() {
    let mut s = Scenario::open(FILE);
    s.select_shape(0);
    for id in [None, Some("grayscale"), Some("blue_warm")] {
        if let Some(id) = id {
            scheme(&mut s, id);
        }
        let theme = s.with(|e, _| ibis_formats::document_theme_colors(&e.presentation().theme_colors).to_vec());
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

/// T17: the scheme by the menu (デザイン > 配色) and by the command search.
fn t17() {
    let preset = crate::shell::theme_panel::THEME_PALETTES.iter().find(|p| p.id == "grayscale").expect("Grayscale");
    let mut s = Scenario::open(FILE);
    s.menu(preset.pptx_command);
    agrees(&mut s, "Grayscale");
    drop(s);
    let mut s = Scenario::open(FILE);
    let item = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == preset.pptx_command)).expect("the command search has the scheme");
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

/// T19: saved after Grayscale and opened again: the same colours; the slide keeps `a:schemeClr` (S7 `a:srgbClr`).
fn t19() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    let path = s.save_as("issue389-t19.pptx");
    let xml = slide_xml(&path, 1);
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#), "S1 keeps accent 1");
    assert!(xml.contains(r#"<a:srgbClr val="4472C4"/>"#), "S7 stays RGB");
    assert!(!xml.contains(r#"<a:srgbClr val="DDDDDD"/>"#), "no grey burnt in");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    agrees(&mut opened, "Grayscale");
}

/// T21: the slide list's thumbnail is drawn from the same slide: after Grayscale the window has S1's grey and no old accent 1.
fn t21() {
    let mut s = Scenario::open(FILE);
    let count = |s: &mut Scenario, label: &str, rgb: u32| {
        let path = s.screenshot(label);
        let image = image::open(&path).expect("the screenshot").to_rgb8();
        image.pixels().filter(|p| (u32::from(p.0[0]) << 16 | u32::from(p.0[1]) << 8 | u32::from(p.0[2])) == rgb).count()
    };
    assert!(count(&mut s, "issue389-pptx-t21-before", 0x156082) > 1000);
    scheme(&mut s, "grayscale");
    assert_eq!(count(&mut s, "issue389-pptx-t21-gray-old", 0x156082), 0, "neither the slide nor its thumbnail keeps the old accent 1");
    assert!(count(&mut s, "issue389-pptx-t21-gray", 0xDDDDDD) > 1000);
}
