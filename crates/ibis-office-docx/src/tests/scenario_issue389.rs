// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #389: a document's shapes, the shapes it inserts and the shape styles of its 図形の書式 follow the colour scheme chosen on the layout tab, as Word's do. Test design
//! `tasks/doc/test-design/issue-389.md` (the document's T1, T4 to T6, T9 to T12, T15, T17 to T19, T21). Office's colours: `test/editing/issue389-office-colours.tsv` (Word 16 by COM, see
//! `crate::shell::theme_shapes_probe`) and `tasks/scratch/issue389/styles.tsv` of `scripts/corpus/issue389_office_shape_styles_win.ps1` (Word's shape styles, `Shape.ShapeStyle`, written into
//! [`WORD_STYLES`]).
use ibis_doc_model::{FlowPos, FlowRunKind, Rgb, Shape};

use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::theme_shapes_probe as probe;
use super::scenarios::DocSteps;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("docx::issue389_t1_theme_shapes_follow_the_scheme", t1),
        ("docx::issue389_t4_transforms_apply_to_the_new_colour", t4),
        ("docx::issue389_t5_switch_and_back", t5),
        ("docx::issue389_t6_inserted_shape_follows_the_scheme", t6),
        ("docx::issue389_t9_style_swatch_shape_follows_the_scheme", t9),
        ("docx::issue389_t10_picked_theme_colour_follows", t10),
        ("docx::issue389_t11_shape_style_swatches_follow_the_scheme", t11),
        ("docx::issue389_t12_format_pane_colour_fields", t12),
        ("docx::issue389_t15_swatch_and_shape_agree", t15),
        ("docx::issue389_t17_every_entry_of_the_scheme", t17),
        ("docx::issue389_t18_undo_redo", t18),
        ("docx::issue389_t19_save_keeps_the_theme_reference", t19),
        ("docx::issue389_t21_export", t21),
    ]
}

const FILE: &str = "test/editing/issue389-shapes.docx";

/// Word's shape styles (`Shape.ShapeStyle` = msoShapeStylePreset N on a new document, by COM): the fill and the line of each of the eight swatches of the pane, in their order
/// (presets 2, —, 9, 10, 11, 12, 14 and 8), new and after Grayscale. The second swatch is accent 1 "lighter 80 %" with an accent 1 line: that fill is the square of Word's colour
/// table (`issue290_word_table.tsv`: C1E4F5 of Office's accent 1; Grayscale's DDDDDD lighter 80 % is F8F8F8).
const WORD_STYLES: [[(u32, u32); 8]; 2] = [
    [(0xFFFFFF, 0x156082), (0xC1E4F5, 0x156082), (0x156082, 0x042433), (0xE97132, 0x622C0F), (0x196B24, 0x052909), (0x0F9ED5, 0x024059), (0x4EA72E, 0x1C440D), (0x000000, 0x000000)],
    [(0xFFFFFF, 0xDDDDDD), (0xF8F8F8, 0xDDDDDD), (0xDDDDDD, 0x5D5D5D), (0xB2B2B2, 0x494949), (0x969696, 0x3C3C3C), (0x808080, 0x323232), (0x4D4D4D, 0x1B1B1B), (0x000000, 0x000000)],
];

/// Two colours the same but for one step of a channel: the second swatch's fill is Word's table square (accent 1 lighter 80 %), which Word works out with its own HLS steps
/// and which rounds a channel one step either way in some squares (`scenario_issue290r`'s T18); the swatch is the reference (`lumMod` 20 %, `lumOff` 80 %) worked out by ECMA-376.
fn near(a: Rgb, b: Rgb) -> bool {
    (0..3).all(|i| ((a.0 >> (8 * i)) & 0xff).abs_diff((b.0 >> (8 * i)) & 0xff) <= 1)
}

fn all_near(got: &[(Rgb, Rgb)], want: &[(Rgb, Rgb)]) -> bool {
    got.len() == want.len() && got.iter().zip(want).all(|(g, w)| near(g.0, w.0) && near(g.1, w.1))
}

/// The floating shapes of the body, in the order of the text.
fn shapes(s: &mut Scenario) -> Vec<Shape> {
    s.with(|e, _| {
        let doc = e.flow().expect("a document");
        let mut out = Vec::new();
        for b in &doc.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &p.runs {
                    if let FlowRunKind::Shape(sh) = &r.kind {
                        out.push((**sh).clone());
                    }
                }
            }
        }
        out
    })
}

/// The place in the text of each floating shape of the body.
fn shape_ats(s: &mut Scenario) -> Vec<FlowPos> {
    crate::issue327_tests::shape_ats(s).into_iter().map(|(_, at)| at).collect()
}

fn scheme(s: &mut Scenario, id: &str) {
    s.update(|e, _, cx| e.apply_docx_theme_colors(id, cx));
}

fn agrees(s: &mut Scenario, office: &str) {
    let differences = probe::differences("docx", office, &shapes(s));
    assert!(differences.is_empty(), "{office}: {differences:#?}");
}

/// T1: the shapes of the file follow Grayscale (S7, an RGB, stays).
fn t1() {
    let mut s = Scenario::open(FILE);
    agrees(&mut s, "original");
    scheme(&mut s, "grayscale");
    agrees(&mut s, "Grayscale");
}

/// T4: the transforms (S2's lumMod, S4's line's shade, S3's stops) work on the new colours (Blue Warm and Office 2013 - 2022).
fn t4() {
    for (id, office) in &probe::SCHEMES[1..] {
        let mut s = Scenario::open(FILE);
        scheme(&mut s, id);
        agrees(&mut s, office);
    }
}

/// T5: Office 2013 - 2022 and back to Office: the colours the file had (a colour is not worked out twice).
fn t5() {
    let mut s = Scenario::open(FILE);
    let before = shapes(&mut s);
    scheme(&mut s, "office_2013_2022");
    agrees(&mut s, "Office 2013 - 2022");
    scheme(&mut s, "grayscale");
    scheme(&mut s, "office");
    agrees(&mut s, "original");
    assert_eq!(shapes(&mut s).iter().map(probe::seen).collect::<Vec<_>>(), before.iter().map(probe::seen).collect::<Vec<_>>());
}

/// A new document, as the menu makes it.
fn new_doc() -> Scenario {
    for key in ["docx.default.theme-colors", "docx.default.theme-fonts", "docx.default.style-set", "docx.default.theme-effects", "docx.default.paragraph-spacing"] {
        crate::shell::settings::remove(key);
    }
    let mut s = Scenario::start_view();
    s.menu("file.new.document");
    s
}

/// 挿入 > 図形 > 四角形 put at the caret, as the user does (the menu arms it, a click puts it); its place in the text.
fn insert_rectangle(s: &mut Scenario) -> FlowPos {
    let (id, _) = s.paragraph(0);
    s.menu("shape.rect");
    s.click_text(FlowPos::new(id, 0));
    *shape_ats(s).last().expect("the shape")
}

fn fill_and_line(shape: &Shape) -> (Rgb, Rgb) {
    let seen = probe::seen(shape);
    (seen.fill.expect("a fill"), seen.line.expect("a line"))
}

/// T6: a rectangle inserted by the menu has Word's colours (accent 1 and accent 1 shade 15 %), and follows Grayscale (the tool's, MCP `docx_insert_shape`: `ibis-doc-service`'s test).
fn t6() {
    let [new, gray] = probe::office_inserted("docx");
    let mut s = new_doc();
    insert_rectangle(&mut s);
    assert_eq!(fill_and_line(&shapes(&mut s)[0]), new, "inserted: Word's accent 1 and its line");
    scheme(&mut s, "grayscale");
    for shape in shapes(&mut s) {
        assert_eq!(fill_and_line(&shape), gray, "after Grayscale: Word's colours");
    }
    // Saved: the colours are the theme's references (`a:schemeClr`), not RGB.
    let xml = saved_document_xml(&mut s, "issue389-t6.docx");
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#) && xml.contains(r#"<a:shade val="15000"/>"#), "the fill and the line refer to accent 1: {xml}");
}

fn saved_document_xml(s: &mut Scenario, name: &str) -> String {
    let path = s.save_as(name);
    probe::saved_part(&path, "word/document.xml")
}

/// Select the shape at `at` and open its 図形の書式.
fn open_pane(s: &mut Scenario, at: FlowPos) {
    s.update(|e, w, cx| {
        e.set_caret(at, false, cx);
        e.select_shape(at, &[]);
        e.open_doc_shape_format(w, cx);
    });
}

/// T9: shapes given the second and the fourth swatch of 図形のスタイル follow Grayscale with Word's colours.
fn t9() {
    let mut s = new_doc();
    insert_rectangle(&mut s);
    insert_rectangle(&mut s);
    for (k, index) in [1usize, 3].into_iter().enumerate() {
        let at = shape_ats(&mut s)[k];
        open_pane(&mut s, at);
        s.update(|e, w, cx| e.apply_shape_style(index, w, cx));
    }
    let colours = |s: &mut Scenario| shapes(s).iter().map(fill_and_line).collect::<Vec<_>>();
    let want = |row: usize| [1usize, 3].map(|i| (Rgb(WORD_STYLES[row][i].0), Rgb(WORD_STYLES[row][i].1))).to_vec();
    let got = colours(&mut s);
    assert!(all_near(&got, &want(0)), "the swatches' colours: Word's {:06X?}, ours {got:06X?}", want(0));
    scheme(&mut s, "grayscale");
    let got = colours(&mut s);
    assert!(all_near(&got, &want(1)), "after Grayscale: Word's {:06X?}, ours {got:06X?}", want(1));
}

/// T10: accent 1 picked in the shape's fill colour table of the toolbar follows Grayscale; a standard colour picked does not.
fn t10() {
    use crate::shell::chrome::{MenuEntry, ToolItem};
    let mut s = new_doc();
    insert_rectangle(&mut s);
    let fill_palette = |s: &mut Scenario| {
        s.with(|e, _| {
            e.toolbar_items().into_iter().find_map(|t| match t {
                ToolItem::Button(b) if b.id == "shape-fill-color" => b.menu.and_then(|m| m.into_iter().find_map(|x| match x { MenuEntry::Palette(p) => Some(p), _ => None })),
                _ => None,
            })
        }).expect("the shape fill's table")
    };
    let accent1 = fill_palette(&mut s).theme[0][4].clone();
    s.update(|e, w, cx| (accent1.item.handler.clone().unwrap())(e, w, cx));
    assert_eq!(probe::seen(&shapes(&mut s)[0]).fill, Some(Rgb(0x156082)));
    scheme(&mut s, "grayscale");
    assert_eq!(probe::seen(&shapes(&mut s)[0]).fill, Some(Rgb(0xDDDDDD)), "accent 1 picked follows the scheme");
    let red = fill_palette(&mut s).standard[2].clone();
    s.update(|e, w, cx| (red.item.handler.clone().unwrap())(e, w, cx));
    scheme(&mut s, "office");
    assert_eq!(probe::seen(&shapes(&mut s)[0]).fill, Some(red.rgb), "a standard colour stays");
}

/// T11: the swatches of 図形のスタイル are Word's on a new document and Grayscale's after it, the pane open while the scheme changes.
fn t11() {
    let mut s = new_doc();
    let at = insert_rectangle(&mut s);
    open_pane(&mut s, at);
    for (row, id) in [(0, None), (1, Some("grayscale"))] {
        if let Some(id) = id {
            scheme(&mut s, id);
        }
        let shown = s.with(|e, _| crate::text_box_panel::shape_style_swatches(e).iter().map(|(f, l, _)| (f.expect("a fill").rgb, l.expect("a line").rgb)).collect::<Vec<_>>());
        let want: Vec<_> = WORD_STYLES[row].iter().map(|&(f, l)| (Rgb(f), Rgb(l))).collect();
        assert!(all_near(&shown, &want), "{id:?}: Word's shape styles {want:06X?}, ours {shown:06X?}");
    }
}

/// T12: the colour fields of the pane (fill, line, text, gradient stop, shadow) show the document's theme in their first row,
/// and the open pane's own fill and line values follow the scheme live (including undo) without turning theme colours into fixed RGB.
fn t12() {
    let mut s = new_doc();
    let at = insert_rectangle(&mut s);
    open_pane(&mut s, at);
    let shown_fill_line = |s: &mut Scenario| {
        s.with(|e, cx| {
            let tb = e.doc_state().and_then(|d| d.text_box.as_ref()).expect("the format pane is open");
            (tb.fill.read(cx).value().to_string(), tb.line.read(cx).value().to_string())
        })
    };
    for id in [None, Some("grayscale"), Some("blue_warm")] {
        if let Some(id) = id {
            scheme(&mut s, id);
        }
        let theme = s.with(|e, _| ibis_formats::document_theme_colors(&e.presentation().theme_colors).to_vec());
        let row = s.with(|e, _| crate::shell::shape_format_pane::field_theme_colors(e).to_vec());
        assert_eq!(row, theme, "{id:?}: the fields' first row is the document's theme");
        let (want_fill, want_line) = fill_and_line(&shapes(&mut s)[0]);
        assert_eq!(shown_fill_line(&mut s), (format!("{:06X}", want_fill.0), format!("{:06X}", want_line.0)), "{id:?}: the open pane's fill and line follow the scheme");
    }
    s.key("cmd-z");
    let (want_fill, want_line) = fill_and_line(&shapes(&mut s)[0]);
    assert_eq!(shown_fill_line(&mut s), (format!("{:06X}", want_fill.0), format!("{:06X}", want_line.0)), "undo: the open pane's fill and line return to Grayscale");
}

/// T15: after Grayscale, S1's fill is the colour of accent 1 in the fields' table.
fn t15() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    let s1 = shapes(&mut s).into_iter().find(|sh| probe::name(sh).as_deref() == Some("S1")).expect("S1");
    let row = s.with(|e, _| crate::shell::shape_format_pane::field_theme_colors(e));
    assert_eq!(probe::seen(&s1).fill, Some(row[4]));
}

/// T17: the scheme chosen by the menu (レイアウト > 配色) and by the command search does the same as T1.
fn t17() {
    let preset = crate::shell::theme_panel::THEME_PALETTES.iter().find(|p| p.id == "grayscale").expect("Grayscale");
    let mut s = Scenario::open(FILE);
    s.menu(preset.docx_command);
    agrees(&mut s, "Grayscale");
    drop(s);
    let mut s = Scenario::open(FILE);
    let item = s.with(|e, _| e.command_search_items().into_iter().find(|i| i.id == preset.docx_command)).expect("the command search has the scheme");
    s.update(|e, w, cx| (item.handler.clone().unwrap())(e, w, cx));
    agrees(&mut s, "Grayscale");
}

/// T18: undo and redo of the scheme take the theme and the shapes back and forth together.
fn t18() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    s.key("cmd-z");
    agrees(&mut s, "original");
    s.key("cmd-shift-z");
    agrees(&mut s, "Grayscale");
}

/// T19: saved after Grayscale and opened again: the same colours, `a:schemeClr` kept in the file (S7 `a:srgbClr`).
fn t19() {
    let mut s = Scenario::open(FILE);
    scheme(&mut s, "grayscale");
    // A shape changed in the pane (its size) is written by the editing path: its colours stay references too.
    let at = shape_ats(&mut s)[0];
    s.update(|e, _, cx| e.run_flow(vec![ibis_doc_model::FlowCommand::SetShapeGeometry { at, size: Some(ibis_doc_model::EmuSize::new(1_200_000, 700_000)), offset: None }], cx));
    let xml = saved_document_xml(&mut s, "issue389-t19.docx");
    assert!(xml.contains(r#"<a:schemeClr val="accent1"/>"#), "S1 keeps accent 1");
    assert!(xml.contains(r#"<a:schemeClr val="accent2"><a:lumMod val="75000"/></a:schemeClr>"#), "S2 keeps its reference");
    assert!(xml.contains(r#"<a:srgbClr val="4472C4"/>"#), "S7 stays RGB");
    assert!(!xml.contains(r#"<a:srgbClr val="DDDDDD"/>"#), "no grey burnt in");
    let path = s.with(|e, _| e.path.clone()).expect("a path");
    drop(s);
    let mut opened = Scenario::open(path.to_str().unwrap());
    agrees(&mut opened, "Grayscale");
}

/// T21: what is drawn after Grayscale (the page the PDF and the print are made of: the same shapes drawn by the same view) has S1's grey, and no pixel of the old accent 1.
fn t21() {
    let mut s = Scenario::open(FILE);
    let count = |s: &mut Scenario, label: &str, rgb: u32| {
        let path = s.screenshot(label);
        let image = image::open(&path).expect("the screenshot").to_rgb8();
        image.pixels().filter(|p| (u32::from(p.0[0]) << 16 | u32::from(p.0[1]) << 8 | u32::from(p.0[2])) == rgb).count()
    };
    assert!(count(&mut s, "issue389-t21-before", 0x156082) > 1000, "S1 is drawn in accent 1 first");
    scheme(&mut s, "grayscale");
    assert_eq!(count(&mut s, "issue389-t21-gray-old", 0x156082), 0, "no shape keeps the old accent 1");
    assert!(count(&mut s, "issue389-t21-gray", 0xDDDDDD) > 1000, "S1 and S8 are drawn in Grayscale's accent 1");
}
