// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #480 (`tasks/doc/test-design/issue-480.md`): cells copied on the spreadsheet screen paste on the presentation screen as a picture
//! from 編集 ＞ 形式を選択して貼り付け ＞ 図形; ⌘V still makes a table. The workbook is `test/fixtures/issue480/tables.xlsx`
//! (`scripts/gen-issue480-fixtures.py`), the presentation `test/editing/pptx-plan.pptx` (its third slide).
//!
//! The tests find the line by its words in the group, not by an id: the id is the implementer's (docs/rule/commandNamingRule.md).
use ibis_doc_model::{CellRange, ShapeKind};

use crate::shell::chrome::{menu_item_display_label, MenuEntry, MenuId};
use crate::shell::scenario::{fixture, Scenario};
use crate::xlsx::ext::*;
use crate::xlsx::scenarios::SheetSteps;

const WORKBOOK: &str = "test/fixtures/issue480/tables.xlsx";
const DECK: &str = "test/editing/pptx-plan.pptx";
/// A document the scenario's own window shows, so that the workbook and the presentation each open in a window the app lists.
const OTHER: &str = "test/editing/docx-report.docx";
/// The group of 編集 the line is in, on the presentation screen.
const GROUP: &str = "menu.group.paste-special";
/// The words of the line #480's answer promised: 「図形」 (i18n-ok: the Japanese words of the menu, which the scenarios show).
const LABEL: &str = "図形";

/// A range of the workbook: its sheet (page) and its last cell (from A1).
#[derive(Clone, Copy)]
struct Case {
    name: &'static str,
    page: usize,
    last_column: u32,
    last_row: u32,
}

const TABLE: Case = Case { name: "table", page: 1, last_column: 2, last_row: 3 };
const ONE: Case = Case { name: "one cell", page: 2, last_column: 0, last_row: 0 };
const MERGED: Case = Case { name: "merged heading", page: 3, last_column: 2, last_row: 3 };
const HIDDEN: Case = Case { name: "hidden column", page: 4, last_column: 3, last_row: 3 };
const LARGE: Case = Case { name: "large", page: 5, last_column: 9, last_row: 29 };

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("shell::issue480_t01_the_line_is_in_the_group", t01_the_line_is_in_the_group),
        ("shell::issue480_t02_table_nothing_selected", t02_table_nothing_selected),
        ("shell::issue480_t03_table_a_shape_selected", t03_table_a_shape_selected),
        ("shell::issue480_t04_one_cell_nothing_selected", t04_one_cell_nothing_selected),
        ("shell::issue480_t05_one_cell_a_shape_selected", t05_one_cell_a_shape_selected),
        ("shell::issue480_t06_merged_nothing_selected", t06_merged_nothing_selected),
        ("shell::issue480_t07_merged_a_shape_selected", t07_merged_a_shape_selected),
        ("shell::issue480_t08_hidden_column_nothing_selected", t08_hidden_column_nothing_selected),
        ("shell::issue480_t09_hidden_column_a_shape_selected", t09_hidden_column_a_shape_selected),
        ("shell::issue480_t10_large_nothing_selected", t10_large_nothing_selected),
        ("shell::issue480_t11_large_a_shape_selected", t11_large_a_shape_selected),
        ("shell::issue480_t12_the_picture_shows_the_fill_borders_and_text", t12_the_picture_shows_the_fill_borders_and_text),
        ("shell::issue480_t13_the_picture_has_no_text_to_edit", t13_the_picture_has_no_text_to_edit),
        ("shell::issue480_t14_saved_and_opened_it_is_a_picture", t14_saved_and_opened_it_is_a_picture),
        ("shell::issue480_t15_one_undo_takes_it_away_and_redo_back", t15_one_undo_takes_it_away_and_redo_back),
        ("shell::issue480_t16_command_v_still_makes_a_table", t16_command_v_still_makes_a_table),
        ("shell::issue480_t17_the_other_lines_of_the_group_stay", t17_the_other_lines_of_the_group_stay),
        ("shell::issue480_t18_the_workbook_is_unchanged", t18_the_workbook_is_unchanged),
        ("shell::issue480_t19_the_spreadsheets_own_picture_paste_stays", t19_the_spreadsheets_own_picture_paste_stays),
        ("shell::issue480_t20_plain_text_makes_no_table_or_text_box", t20_plain_text_makes_no_table_or_text_box),
        ("shell::issue480_t21_a_picture_makes_no_table_or_text_box", t21_a_picture_makes_no_table_or_text_box),
        ("shell::issue480_t22_a_copied_shape_makes_no_table_or_text_box", t22_a_copied_shape_makes_no_table_or_text_box),
        ("shell::issue480_t23_tab_text_from_outside_makes_no_table_or_text_box", t23_tab_text_from_outside_makes_no_table_or_text_box),
        ("shell::issue480_t24_after_the_workbook_is_closed", t24_after_the_workbook_is_closed),
        ("shell::issue480_t25_every_language_has_its_words", t25_every_language_has_its_words),
    ]
}

pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

/// The range of a case on its sheet.
fn range(c: Case) -> CellRange {
    CellRange { first_row: 0, first_column: 0, last_row: c.last_row, last_column: c.last_column }
}

/// The size of a case's range in points: the widths of its shown columns and the heights of its shown rows (a hidden one is 0).
fn range_size(s: &mut Scenario, c: Case) -> (f32, f32) {
    let width: f32 = (0..=c.last_column).map(|i| s.size_pt(&column_name(i))).sum();
    let height: f32 = (0..=c.last_row).map(|i| s.size_pt(&(i + 1).to_string())).sum();
    (width, height)
}

fn column_name(mut i: u32) -> String {
    let mut out = String::new();
    i += 1;
    while i > 0 {
        let r = (i - 1) % 26;
        out.insert(0, (b'A' + r as u8) as char);
        i = (i - 1) / 26;
    }
    out
}

/// The workbook's window with the case's range copied (⌘C): its size in points. (The windows are found by their kind: the workbook is the only one.)
fn copy(c: Case) -> (Scenario, (f32, f32)) {
    // Both files are opened as the app opens a file, each in a window of its own that the app lists, so each can be found again
    // (`use_window_showing`): the scenario's own window, which the app does not list, first opens another document, since a file opened while it
    // shows the start view (or an untouched new document) goes into it.
    let mut s = Scenario::start_view();
    let other = fixture(OTHER);
    s.with_app(move |app| crate::shell::app::open_path_in_app(other, app));
    s.settle();
    let book = fixture(WORKBOOK);
    s.with_app(move |app| crate::shell::app::open_path_in_app(book, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Workbook), "the workbook's window");
    s.size(1200., 720.);
    s.page(c.page);
    s.click_cell("A1");
    s.update(|e, _, _| e.set_selected_ranges(&[range(c)]));
    let size = range_size(&mut s, c);
    s.key("cmd-c");
    (s, size)
}

/// The presentation, opened in a window of the same app (the clipboard is the app's), on its third slide with the slide's keys.
fn to_deck(s: &mut Scenario) {
    let deck = fixture(DECK);
    s.with_app(move |app| crate::shell::app::open_path_in_app(deck, app));
    s.settle();
    assert!(s.use_window_showing(|e| e.path.as_ref().is_some_and(|p| p.ends_with("pptx-plan.pptx"))), "the presentation's window");
    s.size(1200., 720.);
    s.update(|e, w, cx| e.focus_handle.focus(w, cx));
    s.page(3);
    s.update(|e, _, _| e.set_selection(Vec::new()));
}

/// Shows the open document of `kind`: its window, or its tab in the window driven (a file opened from a window may open as a tab of it, K0214).
fn show_kind(s: &mut Scenario, kind: ibis_formats::Kind) -> bool {
    if s.use_window_showing(move |e| e.kind() == kind) {
        return true;
    }
    let tabs = s.with(|e, _| e.tab_count());
    for i in 0..tabs {
        s.update(|e, w, cx| e.select_tab(i, w, cx));
        if s.with(|e, _| e.kind()) == kind {
            return true;
        }
    }
    false
}

/// The lines of 編集 ＞ 形式を選択して貼り付け on this screen: (id, the words the menu draws, grey).
fn group_lines(s: &mut Scenario) -> Vec<(&'static str, String, bool)> {
    s.with(|e, _| {
        let bar = e.menu_bar_all();
        let edit = bar.statics.menus.iter().find(|(m, _)| *m == MenuId::Edit).map(|(_, entries)| entries.clone()).unwrap_or_default();
        let group = edit.iter().find_map(|entry| match entry {
            MenuEntry::Submenu(sub) if sub.id == GROUP => Some(sub.items.clone()),
            _ => None,
        });
        group
            .expect("編集 has the group 形式を選択して貼り付け")
            .iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(i) => Some((i.id, menu_item_display_label(i).to_string(), i.disabled)),
                _ => None,
            })
            .collect()
    })
}

/// The line 「図形」 of the group: its id and whether it is grey.
fn picture_line(s: &mut Scenario) -> Option<(&'static str, bool)> {
    group_lines(s).into_iter().find(|(_, label, _)| label == LABEL).map(|(id, _, grey)| (id, grey))
}

/// Presses 「図形」 (it must be there and not grey).
fn paste_as_picture(s: &mut Scenario) {
    let (id, grey) = picture_line(s).expect("「図形」 in 編集 ＞ 形式を選択して貼り付け");
    assert!(!grey, "「図形」 is not grey with cells copied");
    s.menu(id);
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Counts {
    shapes: usize,
    pictures: usize,
    tables: usize,
    text: usize,
}

fn counts(s: &mut Scenario) -> Counts {
    s.with(|e, _| {
        let shapes = &e.slide().shapes;
        Counts {
            shapes: shapes.len(),
            pictures: shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Picture(_))).count(),
            tables: shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Table(_))).count(),
            text: shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::TextBox(_))).count(),
        }
    })
}

/// The slide's shapes as text (each one's whole state).
fn shapes_text(s: &mut Scenario) -> Vec<String> {
    s.with(|e, _| e.slide().shapes.iter().map(|sh| format!("{sh:?}")).collect())
}

/// Selects a shape of the slide that is not a placeholder (the first shape when there is none): its id.
fn select_a_shape(s: &mut Scenario) -> ibis_doc_model::ShapeId {
    let id = s.with(|e, _| {
        let slide = e.slide();
        slide.shapes.iter().find(|sh| slide.placeholders.get(&sh.id).is_none()).or(slide.shapes.first()).map(|sh| sh.id).expect("a shape on the slide")
    });
    s.update(|e, _, _| e.set_selection(vec![id]));
    id
}

/// The new picture's frame in EMU (the last picture of the slide, which must be selected).
fn new_picture(s: &mut Scenario) -> ibis_doc_model::EmuRect {
    s.with(|e, _| {
        let selected = e.selected_shapes();
        assert_eq!(selected.len(), 1, "the pasted picture alone is selected");
        assert!(matches!(selected[0].kind, ShapeKind::Picture(_)), "what is selected is a picture: {:?}", selected[0].kind);
        selected[0].frame
    })
}

/// T02–T11: one case pasted with 「図形」, with nothing selected or with a shape selected.
fn paste_case(c: Case, shape_selected: bool) {
    let (mut s, (width_pt, height_pt)) = copy(c);
    to_deck(&mut s);
    let selected = shape_selected.then(|| select_a_shape(&mut s));
    let before = counts(&mut s);
    let shapes_before = shapes_text(&mut s);
    paste_as_picture(&mut s);
    let after = counts(&mut s);
    assert_eq!(after, Counts { shapes: before.shapes + 1, pictures: before.pictures + 1, ..before }, "{}: one picture more, no table or text box", c.name);
    let shapes_after = shapes_text(&mut s);
    assert_eq!(&shapes_after[..shapes_before.len()], &shapes_before[..], "{}: the shapes there before are as they were", c.name);
    let frame = new_picture(&mut s);
    let emu = ibis_doc_model::EMU_PER_POINT as f32;
    let (w, h) = (frame.width as f32 / emu, frame.height as f32 / emu);
    let (want, got) = (width_pt / height_pt, w / h);
    assert!((got / want - 1.).abs() <= 0.03, "{}: the picture's width ÷ height {got:.3} is the range's {want:.3}", c.name);
    let slide = s.with(|e, _| e.presentation().slide_size);
    if width_pt * emu <= slide.width as f32 && height_pt * emu <= slide.height as f32 {
        assert!((w / width_pt - 1.).abs() <= 0.05 && (h / height_pt - 1.).abs() <= 0.05, "{}: the picture {w:.1} × {h:.1} pt is the range's {width_pt:.1} × {height_pt:.1} pt", c.name);
    }
    let (cx, cy) = (frame.x + frame.width / 2, frame.y + frame.height / 2);
    assert!(cx >= 0 && cy >= 0 && cx <= slide.width && cy <= slide.height, "{}: the picture's centre is on the slide", c.name);
    if let Some(id) = selected {
        assert!(s.with(|e, _| e.slide().shape(id).is_some()), "{}: the shape selected before is still there", c.name);
    }
}

fn t01_the_line_is_in_the_group() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let (_, grey) = picture_line(&mut s).expect("「図形」 in 編集 ＞ 形式を選択して貼り付け");
    assert!(!grey, "not grey with cells copied");
}

fn t02_table_nothing_selected() {
    paste_case(TABLE, false);
}
fn t03_table_a_shape_selected() {
    paste_case(TABLE, true);
}
fn t04_one_cell_nothing_selected() {
    paste_case(ONE, false);
}
fn t05_one_cell_a_shape_selected() {
    paste_case(ONE, true);
}
fn t06_merged_nothing_selected() {
    paste_case(MERGED, false);
}
fn t07_merged_a_shape_selected() {
    paste_case(MERGED, true);
}
fn t08_hidden_column_nothing_selected() {
    paste_case(HIDDEN, false);
}
fn t09_hidden_column_a_shape_selected() {
    paste_case(HIDDEN, true);
}
fn t10_large_nothing_selected() {
    paste_case(LARGE, false);
}
fn t11_large_a_shape_selected() {
    paste_case(LARGE, true);
}

/// The window's pixels and how many pixels a point is.
fn pixels(s: &mut Scenario) -> (u32, Vec<u8>, f32) {
    let viewport = s.update(|_, w, _| w.viewport_size().width);
    let (width, raw) = s.picture();
    (width, raw, width as f32 / f32::from(viewport))
}

fn rgb_at(width: u32, raw: &[u8], x: f32, y: f32) -> [u8; 3] {
    let i = ((y.round() as u32 * width + x.round() as u32) * 4) as usize;
    [raw[i], raw[i + 1], raw[i + 2]]
}

/// T12: the picture shows the table: A1's fill (4472C4), the black border between B and C, and the dark marks of B3's number.
fn t12_the_picture_shows_the_fill_borders_and_text() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    paste_as_picture(&mut s);
    let frame = new_picture(&mut s);
    s.update(|e, _, _| e.set_selection(Vec::new()));
    let layout = s.with(|e, _| e.slide_layout().expect("the slide is laid out"));
    let (width, raw, scale) = pixels(&mut s);
    // The window point of a place of the picture, as a fraction of its width and height (the three columns and four rows are of one size).
    let at = |fx: f32, fy: f32| {
        let x = f32::from(layout.origin.x + layout.to_px(frame.x + (frame.width as f32 * fx) as i64));
        let y = f32::from(layout.origin.y + layout.to_px(frame.y + (frame.height as f32 * fy) as i64));
        (x * scale, y * scale)
    };
    let (x, y) = at(1. / 6., 1. / 8.);
    let fill = rgb_at(width, &raw, x, y);
    let want = [0x44, 0x72, 0xc4];
    assert!(fill.iter().zip(want).all(|(a, b)| (*a as i32 - b as i32).abs() <= 24), "A1's fill: {fill:02x?}, want {want:02x?}");
    // The border between B and C on row 3: the darkest pixel across it (two points either side).
    let (bx, by) = at(2. / 3., 5. / 8.);
    let darkest = (-(2. * scale) as i32..=(2. * scale) as i32).map(|d| rgb_at(width, &raw, bx + d as f32, by).iter().map(|v| *v as u32).sum::<u32>()).min().unwrap();
    assert!(darkest < 3 * 140, "a dark border between B and C (darkest {darkest})");
    // B3 holds a number: some of its pixels are dark (text), away from its borders.
    let (x0, y0) = at(1. / 3. + 0.03, 2. / 4. + 0.05);
    let (x1, y1) = at(2. / 3. - 0.03, 3. / 4. - 0.05);
    let mut dark = 0;
    let mut y = y0;
    while y < y1 {
        let mut x = x0;
        while x < x1 {
            if rgb_at(width, &raw, x, y).iter().map(|v| *v as u32).sum::<u32>() < 3 * 100 {
                dark += 1;
            }
            x += 1.;
        }
        y += 1.;
    }
    assert!(dark > 0, "B3's number is drawn in the picture");
    s.screenshot("issue480-picture");
}

/// T13: the picture has no text to edit: a double-click on it does not start editing text, and no shape of the slide holds the cells' words.
fn t13_the_picture_has_no_text_to_edit() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    paste_as_picture(&mut s);
    let index = s.with(|e, _| e.slide().shapes.len() - 1);
    s.double_click_shape(index);
    assert!(s.with(|e, _| e.text_editing().is_none()), "no text is edited in the picture");
    let words = shapes_text(&mut s).into_iter().filter(|t| t.contains("数量") || t.contains("りんご")).count(); // i18n-ok: the fixture's words
    assert_eq!(words, 0, "no shape holds the cells' words as text");
}

/// T14: saved and opened again, the slide has the picture (and no more tables than before).
fn t14_saved_and_opened_it_is_a_picture() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let before = counts(&mut s);
    paste_as_picture(&mut s);
    s.save_as("issue480-picture.pptx");
    let saved = s.reopen();
    let slide = &saved.slides[2];
    assert_eq!(slide.shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Picture(_))).count(), before.pictures + 1, "the picture is saved");
    assert_eq!(slide.shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Table(_))).count(), before.tables, "no table is saved");
}

/// T15: one undo takes the picture away (the slide is as before); redo puts it back.
fn t15_one_undo_takes_it_away_and_redo_back() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let before = shapes_text(&mut s);
    paste_as_picture(&mut s);
    let after = shapes_text(&mut s);
    s.key("cmd-z");
    assert_eq!(shapes_text(&mut s), before, "one undo: the slide as before");
    s.key("cmd-shift-z");
    assert_eq!(shapes_text(&mut s), after, "redo: the picture again");
}

/// T16 (unchanged): ⌘V of the copied cells still makes a table with their words, not a picture.
fn t16_command_v_still_makes_a_table() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let before = counts(&mut s);
    s.key("cmd-v");
    let after = counts(&mut s);
    assert_eq!(after.tables, before.tables + 1, "⌘V makes a table");
    assert_eq!(after.pictures, before.pictures, "⌘V makes no picture");
    let cells = s.with(|e, _| match e.selected_shapes().first().map(|sh| &sh.kind) {
        Some(ShapeKind::Table(t)) => t.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.text.text())).collect::<Vec<_>>(),
        other => panic!("the table is selected, got {other:?}"),
    });
    assert!(cells.iter().any(|t| t == "数量") && cells.iter().any(|t| t == "りんご"), "the table has the cells' words: {cells:?}"); // i18n-ok: the fixture's words
}

/// T17 (unchanged): the other lines of the group are still there, with their words, in their order.
fn t17_the_other_lines_of_the_group_stay() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let lines = group_lines(&mut s);
    let place = |id: &str| lines.iter().position(|(i, _, _)| *i == id);
    let (matched, plain) = (place("edit.paste-match"), place("edit.paste-plain"));
    assert!(matched.is_some() && plain.is_some() && matched < plain, "貼り付け先の書式に合わせる before テキストのみ: {lines:?}");
    // The words the menu draws (a line holds a key of the tables until it is drawn, as `menu.as.slide.edit.paste-plain` here).
    assert_eq!(lines[matched.unwrap()].1, "貼り付け先の書式に合わせる", "the words of edit.paste-match"); // i18n-ok: the menu's words
    assert_eq!(lines[plain.unwrap()].1, "テキストのみ", "the words of edit.paste-plain"); // i18n-ok: the menu's words
}

/// T18: pasting the picture changes nothing in the workbook (the copied cells show what they showed).
fn t18_the_workbook_is_unchanged() {
    let (mut s, _) = copy(TABLE);
    let cells = ["A1", "B1", "C1", "A2", "B2", "C2", "A4", "C4"];
    let shown: Vec<String> = cells.iter().map(|c| s.shown(c)).collect();
    to_deck(&mut s);
    paste_as_picture(&mut s);
    assert!(show_kind(&mut s, ibis_formats::Kind::Workbook), "back to the workbook");
    s.page(TABLE.page);
    let again: Vec<String> = cells.iter().map(|c| s.shown(c)).collect();
    assert_eq!(again, shown, "the workbook's cells");
}

/// T19 (unchanged): on the spreadsheet screen, 形式を選択して貼り付け ＞ 図 still pastes the cells as a picture on the sheet.
fn t19_the_spreadsheets_own_picture_paste_stays() {
    let (mut s, _) = copy(TABLE);
    let pictures = |s: &mut Scenario| s.with(|e, _| e.slide().shapes.iter().filter(|sh| matches!(sh.kind, ShapeKind::Picture(_))).count());
    let before = pictures(&mut s);
    s.click_cell("F2");
    s.menu("xlsx.paste-picture");
    assert_eq!(pictures(&mut s), before + 1, "a picture on the sheet");
}

/// T20–T23: with no cells of the spreadsheet screen on the clipboard, 「図形」 is grey or absent, or pressed it makes no table and no text box
/// (at most one picture), and the slide's shapes are as they were.
fn without_cells(put: impl FnOnce(&mut Scenario)) {
    let mut s = Scenario::open(DECK);
    s.update(|e, w, cx| e.focus_handle.focus(w, cx));
    s.page(3);
    put(&mut s);
    s.update(|e, _, _| e.set_selection(Vec::new()));
    let before = counts(&mut s);
    let shapes_before = shapes_text(&mut s);
    if let Some((id, false)) = picture_line(&mut s) {
        s.menu(id);
    }
    let after = counts(&mut s);
    assert_eq!((after.tables, after.text), (before.tables, before.text), "no table or text box");
    assert!(after.pictures <= before.pictures + 1 && after.shapes - after.pictures == before.shapes - before.pictures, "at most one picture: {before:?} → {after:?}");
    assert_eq!(&shapes_text(&mut s)[..shapes_before.len()], &shapes_before[..], "the shapes there before are as they were");
}

fn t20_plain_text_makes_no_table_or_text_box() {
    without_cells(|s| s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("a plain line".to_string()))));
}

fn t21_a_picture_makes_no_table_or_text_box() {
    let mut png = Vec::new();
    image::RgbaImage::from_pixel(8, 8, image::Rgba([0x44, 0x72, 0xc4, 0xff])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    without_cells(move |s| {
        let picture = gpui_kit::Image { format: gpui_kit::ImageFormat::Png, bytes: png.into(), id: 0 };
        s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_image(&picture)));
    });
}

fn t22_a_copied_shape_makes_no_table_or_text_box() {
    without_cells(|s| {
        select_a_shape(s);
        s.key("cmd-c");
    });
}

fn t23_tab_text_from_outside_makes_no_table_or_text_box() {
    without_cells(|s| s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string("item\tcount\napple\t3\n".to_string()))));
}

/// T24: the workbook closed after the copy (ファイル ＞ 閉じる; it is unchanged, so nothing is asked), 「図形」 still pastes the cells as one picture.
fn t24_after_the_workbook_is_closed() {
    let (mut s, _) = copy(TABLE);
    s.menu("file.close");
    s.settle();
    to_deck(&mut s);
    assert!(!s.use_window_showing(|e| e.kind() == ibis_formats::Kind::Workbook), "the workbook is closed");
    let before = counts(&mut s);
    paste_as_picture(&mut s);
    assert_eq!(counts(&mut s), Counts { shapes: before.shapes + 1, pictures: before.pictures + 1, ..before }, "one picture");
}

/// T25: every language has words for the line (its id is a key of each language's table, not empty).
fn t25_every_language_has_its_words() {
    let (mut s, _) = copy(TABLE);
    to_deck(&mut s);
    let (id, _) = picture_line(&mut s).expect("「図形」 in 編集 ＞ 形式を選択して貼り付け");
    let root = crate::shell::scenario::repo_root().join("crates/ibis-office-base/i18n");
    let mut missing = Vec::new();
    for language in std::fs::read_dir(&root).unwrap().flatten().filter(|d| d.path().is_dir()) {
        let found = std::fs::read_dir(language.path()).unwrap().flatten().any(|f| {
            std::fs::read_to_string(f.path()).is_ok_and(|t| t.lines().any(|l| l.split_once('\t').is_some_and(|(k, v)| k == id && !v.trim().is_empty())))
        });
        if !found {
            missing.push(language.file_name().to_string_lossy().to_string());
        }
    }
    assert!(missing.is_empty(), "{id} has no words in {missing:?}");
}
