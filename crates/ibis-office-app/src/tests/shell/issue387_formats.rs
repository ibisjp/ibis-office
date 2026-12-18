// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #387 on every screen (design: `tasks/doc/test-design/issue-387.md`, T7, T10, T15 to T17): the font box shows the typeface of the slot of the
//! characters at the caret or selected (Latin letters the Latin typeface, ideographs the East Asian one), in a document's text box, on a slide and in a
//! sheet's shape, as in a document's own text (`docx::issue387_*`); one rule decides it (`ibis_doc_model::slot_typeface_in`, through
//! `TextBody::shown_typefaces`). A typeface picked from the box goes to the slots by its font's code pages (`Resources::is_east_asian_code_page_typeface`):
//! an East Asian one to both, a Latin one to the Latin text only. A cell of a sheet has one typeface (Excel's `font/name`, no slots): its box shows it.

use super::Scenario;
use crate::shell::chrome::{MenuEntry, ToolItem};
use crate::xlsx::scenarios::SheetSteps as _;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue387_t15_text_in_a_document_text_box", t15 as fn()),
        ("shell::issue387_t16_cell_font_field", t16),
        ("shell::issue387_t16_text_in_a_sheet_shape", t16_shape),
        ("shell::issue387_t17_slide_font_field", t17),
        ("shell::issue387_t17_slide_table_cell", t17_table),
        ("shell::issue387_t17_document_table_cell", t17_doc_table),
        ("shell::issue387_t7_english_ui_names_follow_the_caret", t7),
        ("shell::issue387_t10_the_font_box_is_the_one_entry_that_guesses_slots", t10),
        ("shell::issue434_t09_xlsx_pptx_empty_font_non_regression", issue434_t09_xlsx_pptx_empty_font_non_regression),
    ]
}

const NSIMSUN: &str = "新宋体"; // i18n-ok（フォント名。訳さない）
const TEXT: &str = "中文测试 ABC 123"; // i18n-ok（試験の文。中国語の字と欧文）
const TNR: &str = "Times New Roman";

/// The value the font box shows.
fn field(s: &mut Scenario) -> String {
    s.with(|e, _| match e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) {
        // As the box draws it (`font_label`: 新宋体 and NSimSun are one typeface, named in the UI's language).
        Some(ToolItem::Select { value, .. }) => crate::shell::i18n::font_label(&value).to_string(),
        _ => panic!("no font box"),
    })
}

/// Pick `name` in the font box's list (by its name, or the name the UI shows it under).
fn pick(s: &mut Scenario, name: &str) {
    let labels = [name.to_string(), crate::shell::i18n::font_label(name).to_string()];
    let handler = s.with(move |e, _| {
        let Some(ToolItem::Select { menu, .. }) = e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) else { panic!("no font box") };
        menu.into_iter()
            .find_map(|m| if let MenuEntry::Item(i) = m { (i.id.ends_with(".font") && labels.contains(&i.label.to_string())).then_some(i.handler).flatten() } else { None })
            .unwrap_or_else(|| panic!("no font {} in the list", labels[0]))
    });
    s.update(|e, window, cx| handler(e, window, cx));
    s.settle();
}

/// The names of the font box's list.
fn listed(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let Some(ToolItem::Select { menu, .. }) = e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) else { panic!("no font box") };
        menu.into_iter().filter_map(|m| if let MenuEntry::Item(i) = m { i.id.ends_with(".font").then(|| i.label.to_string()) } else { None }).collect()
    })
}

/// Two East Asian typefaces of the list and of this PC (`Scenario::east_asian_typefaces`: the candidates of the OS, in one place).
fn two_east_asian(s: &mut Scenario) -> (String, String) {
    let list = listed(s);
    let found: Vec<String> = s.east_asian_typefaces().into_iter().map(|n| crate::shell::i18n::font_label(&n).to_string()).filter(|l| list.contains(l)).collect(); // the box and the list name a typeface as the UI does
    assert!(found.len() >= 2, "two East Asian typefaces in the list: {found:?}");
    (found[0].clone(), found[1].clone())
}

/// Type `TEXT` into the text being edited, select it all and set it in an East Asian typeface for its ideographs and Times New Roman for its letters,
/// through the font box (an East Asian typeface: both slots; Times New Roman then the Latin ones only). The caret ends after the text.
fn type_and_set(s: &mut Scenario, east: &str) {
    s.key("cmd-a");
    s.type_text(TEXT);
    s.settle();
    s.key("cmd-a");
    pick(s, east);
    pick(s, TNR);
    s.key("end");
    s.settle();
}

/// At the end (after 3), then 9 to the left (after 测), then the first four selected and `other` picked, then Arial on ABC. The caret goes by the arrows only
/// (Home and End go to the painted line's ends, and a narrow table cell wraps the text); an arrow without Shift first collapses a selection to its side.
fn walk(s: &mut Scenario, what: &str, east: &str, other: &str) {
    let keys = |s: &mut Scenario, key: &str, times: usize| {
        for _ in 0..times {
            s.key(key);
        }
        s.settle();
    };
    assert_eq!(field(s), TNR, "{what}: after 123");
    keys(s, "left", 9);
    assert_eq!(field(s), east, "{what}: after 测");
    keys(s, "left", 3);
    keys(s, "shift-right", 4);
    assert_eq!(field(s), east, "{what}: 中文测试 selected");
    pick(s, other);
    assert_eq!(field(s), other, "{what}: {other} picked on the ideographs");
    // To the selection's end (after 试), then over " ABC 123".
    keys(s, "right", 1 + 8);
    assert_eq!(field(s), TNR, "{what}: the letters keep Times New Roman");
    keys(s, "left", 7);
    keys(s, "shift-right", 3);
    pick(s, "Arial");
    assert_eq!(field(s), "Arial", "{what}: Arial on ABC");
    // To the selection's start (before A), then back to after 中.
    keys(s, "left", 1 + 4);
    assert_eq!(field(s), other, "{what}: the ideographs keep {other}");
}

/// Type, set and walk in the text being edited.
fn check(s: &mut Scenario, what: &str) {
    let (east, other) = two_east_asian(s);
    type_and_set(s, &east);
    walk(s, what, &east, &other);
}

/// A new file of `kind`, as ファイル > 新規 makes it.
fn new_file(kind: ibis_formats::Kind) -> Scenario {
    let mut s = Scenario::start_view();
    s.update(|e, window, cx| e.new_file(kind, window, cx));
    s.settle();
    s
}

/// T15: a text box of a document.
fn t15() {
    let mut s = Scenario::open("test/editing/issue387/d-zh.docx");
    super::scenario_fix::docx_open_box_edit(&mut s);
    check(&mut s, "document text box");
}

/// T17: a shape of a slide.
fn t17() {
    let mut s = new_file(ibis_formats::Kind::Presentation);
    s.double_click_shape(0);
    s.settle();
    check(&mut s, "slide");
}

/// T17: a cell of a slide's table (its text is a text body like a shape's).
fn t17_table() {
    let mut s = new_file(ibis_formats::Kind::Presentation);
    s.update(|e, window, cx| e.insert_slide_table_with(2, 2, None, window, cx));
    s.settle();
    s.update(|e, window, cx| {
        let shape = e.selected_shapes().first().map(|sh| sh.id).expect("the table is selected");
        e.begin_table_cell_edit(shape, (0, 0), window, cx);
    });
    s.settle();
    assert!(s.with(|e, _| e.text_editing().is_some_and(|t| t.cell == Some((0, 0)))), "the cell is edited");
    check(&mut s, "slide table cell");
}

/// T17: a cell of a document's table (d-zh-table: 中文测试 ABC 123 in the one cell, 新宋体 and Times New Roman by the document's defaults).
fn t17_doc_table() {
    let mut s = Scenario::open("test/editing/issue387/d-zh-table.docx");
    crate::shell::i18n::show(crate::shell::i18n::Language::English);
    let para = s.with(|e, _| {
        let flow = e.presentation().flow.as_ref().expect("a document");
        flow.body.iter().find_map(|b| match b {
            ibis_doc_model::Block::Table(t) => t.rows[0].cells[0].blocks.iter().find_map(|b| if let ibis_doc_model::Block::Paragraph(p) = b { Some(p.id) } else { None }),
            _ => None,
        })
    }).expect("the cell's paragraph");
    { use crate::docx::scenarios::DocSteps as _; s.click_text(ibis_doc_model::FlowPos { para, offset: TEXT.chars().count() }); }
    s.settle();
    let east = crate::shell::i18n::font_label(NSIMSUN).to_string();
    let (a, b) = two_east_asian(&mut s);
    let other = if a == east { b } else { a };
    walk(&mut s, "document table cell", &east, &other);
}

/// T16: a shape of a sheet.
fn t16_shape() {
    let mut s = new_file(ibis_formats::Kind::Workbook);
    s.menu("insert.text-box");
    s.place_armed();
    s.settle();
    check(&mut s, "sheet shape");
}

/// T16: a cell has one typeface (Excel's `font/name`): the box shows it on its ideographs and its letters alike, and a typeface picked is the cell's.
fn t16() {
    let mut s = new_file(ibis_formats::Kind::Workbook);
    s.click_cell("B2");
    s.type_text(TEXT);
    s.key("enter");
    s.click_cell("B2");
    s.settle();
    let cell = field(&mut s);
    assert!(!cell.is_empty(), "the cell's typeface");
    s.key("f2");
    s.key("end");
    s.settle();
    assert_eq!(field(&mut s), cell, "editing, after 123");
    s.key("home");
    s.key("right");
    s.settle();
    assert_eq!(field(&mut s), cell, "editing, after 中");
    s.key("escape");
    let (east, _) = two_east_asian(&mut s);
    let east = east.as_str();
    pick(&mut s, east);
    assert_eq!(field(&mut s), east, "{east} picked on the cell");
    pick(&mut s, "Arial");
    assert_eq!(field(&mut s), "Arial", "Arial picked on the cell");
}

/// T7: in the English UI the box names the typefaces in English (新宋体 as NSimSun) and still follows the caret.
fn t7() {
    let mut s = Scenario::open("test/editing/issue387/d-zh.docx");
    crate::shell::i18n::show(crate::shell::i18n::Language::English);
    let (para, _) = { use crate::docx::scenarios::DocSteps as _; s.paragraph(0) };
    let click = |s: &mut Scenario, offset: usize| {
        use crate::docx::scenarios::DocSteps as _;
        s.click_text(ibis_doc_model::FlowPos { para, offset });
        s.settle();
    };
    // The name the English UI gives 新宋体: its English name from the font file (NSimSun) on every system that has the font.
    let label = crate::shell::i18n::font_label(NSIMSUN).to_string();
    let installed = crate::render::shape_view::typeface_name_in(NSIMSUN, &[0x0409]).is_some();
    if installed {
        assert_eq!(label, "NSimSun", "the English UI names 新宋体 by its English name"); // i18n-ok（フォント名。訳さない）
    }
    click(&mut s, 2);
    assert_eq!(field(&mut s), label, "the ideographs");
    if installed {
        // The list's checked item is the box's typeface, whichever name the system's list gives it (NSimSun on Windows).
        assert_eq!(checked(&mut s), vec![label.clone()], "the list marks the typeface the box shows");
    }
    click(&mut s, 7);
    assert_eq!(field(&mut s), TNR, "the letters");
    click(&mut s, 1);
    assert_eq!(field(&mut s), label, "back on the ideographs");
    if installed {
        // One typeface whichever name it is given; in Chinese its Chinese name.
        assert!(crate::shell::i18n::same_typeface(NSIMSUN, "NSimSun"));
        crate::shell::i18n::show(crate::shell::i18n::Language::SimplifiedChinese);
        assert_eq!(crate::shell::i18n::font_label("NSimSun").to_string(), NSIMSUN, "the Chinese UI names NSimSun by its Chinese name");
        assert_eq!(field(&mut s), NSIMSUN);
        crate::shell::i18n::show(crate::shell::i18n::Language::English);
    }
}

/// The labels of the checked items of the font box's list.
fn checked(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| {
        let Some(ToolItem::Select { menu, .. }) = e.toolbar_items().into_iter().find(|i| matches!(i, ToolItem::Select { id: "font", .. })) else { panic!("no font box") };
        let mut labels: Vec<String> = menu.into_iter().filter_map(|m| if let MenuEntry::Item(i) = m { (i.id.ends_with(".font") && i.checked).then(|| i.label.to_string()) } else { None }).collect();
        labels.dedup();
        labels
    })
}

/// T10: of the ways to set a typeface, only the font box's list (the toolbar, the mini toolbar and the menus build it with `build_font_menu_entries`, the typed
/// name chooses an item of it) has to decide the slots; the font dialog and the style panel have a field for each slot, and the MCP tool takes the slots it is
/// given (`FontArg`). Each screen's list goes through the one rule: the document's `picked_font_change`, the slide's and the sheet shape's
/// `CharacterFormat::picked_typeface`, both asking `Resources::is_east_asian_code_page_typeface`.
fn t10() {
    let root = crate::shell::scenario::repo_root().join("crates");
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
    let docx = read("ibis-office-docx/src/toolbar.rs");
    let pptx = read("ibis-office-pptx/src/chrome.rs");
    let xlsx = read("ibis-office-xlsx/src/shape_edit.rs");
    let text_box = read("ibis-office-docx/src/text_box_panel.rs");
    assert!(docx.contains("res.is_east_asian_code_page_typeface(name)"), "the document's list");
    assert!(pptx.contains("CharacterFormat::picked_typeface(f, east_asian)") && pptx.contains("is_east_asian_code_page_typeface(f)"), "the slide's list");
    assert!(xlsx.contains("CharacterFormat::picked_typeface(f, east_asian)") && xlsx.contains("is_east_asian_code_page_typeface(f)"), "the sheet shape's");
    assert!(text_box.contains("RunChange::Font(f) => format.latin_font"), "a document's text box takes the Latin change as the Latin slots only");
    // No other place guesses the slots from a list of names.
    for (name, text) in [("docx toolbar", &docx), ("pptx chrome", &pptx), ("xlsx shape_edit", &xlsx)] {
        assert!(!text.contains(concat!("is_east_asian_", "typeface(f)")), "{name} decides the slots by a list of names");
    }
}

/// #434 T09 (R7): picking a Latin font on an empty XLSX cell or an empty PPTX text box keeps the
/// chosen font in the font field immediately and applies it to subsequently typed text.
fn issue434_t09_xlsx_pptx_empty_font_non_regression() {
    // 1. Empty cell on a new XLSX workbook.
    {
        let mut s_xlsx = new_file(ibis_formats::Kind::Workbook);
        let font_xlsx = listed(&mut s_xlsx)
            .into_iter()
            .find(|n| matches!(n.as_str(), "Arial" | "DejaVu Sans" | "Liberation Sans" | "IBM Plex Sans"))
            .unwrap_or_else(|| "Arial".to_string());
        pick(&mut s_xlsx, &font_xlsx);
        assert_eq!(field(&mut s_xlsx), font_xlsx, "T09 XLSX: empty cell shows picked font immediately");
        s_xlsx.type_text("Hello");
        s_xlsx.key("enter");
        s_xlsx.settle();
        s_xlsx.key("up");
        s_xlsx.settle();
        assert_eq!(field(&mut s_xlsx), font_xlsx, "T09 XLSX: typed cell keeps picked font");
    }

    // 2. Empty shape text box on a new PPTX slide.
    {
        let mut s_pptx = new_file(ibis_formats::Kind::Presentation);
        s_pptx.double_click_shape(0);
        s_pptx.settle();
        s_pptx.key("cmd-a");
        s_pptx.key("backspace");
        s_pptx.settle();
        let font_pptx = listed(&mut s_pptx)
            .into_iter()
            .find(|n| matches!(n.as_str(), "Arial" | "DejaVu Sans" | "Liberation Sans" | "IBM Plex Sans"))
            .unwrap_or_else(|| "Arial".to_string());
        pick(&mut s_pptx, &font_pptx);
        assert_eq!(field(&mut s_pptx), font_pptx, "T09 PPTX: empty shape text box shows picked font immediately");
        s_pptx.type_text("Hello");
        s_pptx.settle();
        assert_eq!(field(&mut s_pptx), font_pptx, "T09 PPTX: typed shape text keeps picked font");
    }
}
