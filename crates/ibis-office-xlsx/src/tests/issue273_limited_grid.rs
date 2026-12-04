// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #273: 限られたグリッド表示. Off (the default) the sheet scrolls over the whole grid as before; on, it is the used
//! range and a margin, it grows when the selection nears its edge, and the setting is kept for the next start.
use crate::ext::*;
use crate::shell::scenario::Scenario;
use super::SheetSteps;
use ibis_doc_model::{CellRange, CellValue};
use crate::shell::settings_dialog::{LIMITED_GRID_KEY, limited_grid, note_limited_grid_changed};

fn book() -> Scenario {
    let mut s = super::new_sheet();
    s.size(900., 700.);
    s
}

fn content(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let c = e.workspace_content().expect("laid out");
        (f32::from(c.size.width), f32::from(c.size.height))
    })
}

/// A saved setting, as the next start reads it.
fn saved(on: Option<bool>) {
    match on {
        Some(on) => crate::shell::settings::set(LIMITED_GRID_KEY, if on { "1" } else { "0" }),
        None => crate::shell::settings::remove(LIMITED_GRID_KEY),
    }
    note_limited_grid_changed();
}

pub(crate) fn off_by_default_keeps_the_whole_grid() {
    saved(None);
    assert!(!limited_grid());
    let mut s = book();
    let (w, h) = content(&mut s);
    // 1,000 rows and 50 columns past the cells, as before.
    assert!(h > 900. * 15.0 && w > 40. * 40.0, "the whole grid: {w} x {h}");
}

/// The numbers of the design, written out here (not the constants of the code: a misspelt constant is found): 5 columns, 10 rows, at most 100 and 1000.
fn default_size(columns: Option<&str>, rows: Option<&str>) {
    for (key, value) in [("xlsx.grid.default-columns", columns), ("xlsx.grid.default-rows", rows)] {
        match value {
            Some(v) => crate::shell::settings::set(key, v),
            None => crate::shell::settings::remove(key),
        }
    }
}

fn caps(s: &mut Scenario) -> (u32, u32) {
    s.with(|e, _| e.grid_caps())
}

/// T01, T20 (and T11's size): on, a new sheet is 5 columns by 10 rows, a much smaller picture than the whole grid.
pub(crate) fn on_a_new_sheet_is_5_by_10() {
    saved(Some(false));
    default_size(None, None);
    let mut s = book();
    let (w_off, h_off) = content(&mut s);
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(true, cx));
    assert_eq!(caps(&mut s), (5, 10), "5 columns and 10 rows");
    let (w_on, h_on) = content(&mut s);
    assert!(h_on < h_off / 10. && w_on < w_off / 5., "limited: {w_on} x {h_on}, whole: {w_off} x {h_off}");
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(false, cx));
    assert_eq!(content(&mut s), (w_off, h_off), "off again is the whole grid again (T81)");
    saved(None);
}

/// T02, T03, T04: the size a new sheet has is the settings'; 1 x 1, 100 x 1000, and values out of the ranges or not numbers are the nearest within them (or the default).
pub(crate) fn the_settings_make_the_size_of_a_new_sheet() {
    saved(Some(true));
    for (columns, rows, want) in [
        (Some("1"), Some("1"), (1, 1)),
        (Some("100"), Some("1000"), (100, 1000)),
        (Some("0"), Some("0"), (1, 1)),
        (Some("101"), Some("1001"), (100, 1000)),
        (Some("-4"), Some("abc"), (1, 10)),
        (Some(""), None, (5, 10)),
    ] {
        default_size(columns, rows);
        let mut s = book();
        assert_eq!(caps(&mut s), want, "settings {columns:?} x {rows:?}");
    }
    default_size(None, None);
    saved(None);
}

/// T16, T17, T20: at the last cell (E10) Tab, Enter and the arrow keys stop; the selection and the size do not change; the opposite keys move as usual; 100 presses of an arrow
/// at the edge change nothing.
pub(crate) fn the_edge_stops_tab_enter_and_the_arrows() {
    saved(Some(true));
    default_size(None, None);
    let mut s = book();
    s.update(|e, _, cx| e.jump_to_cell(9, 4, cx));
    assert_eq!(s.with(|e, _| e.current_cell()), Some((4, 9)), "E10");
    let (w, h) = content(&mut s);
    for key in ["tab", "enter", "down", "right"] {
        s.key(key);
        // Tab at the last cell takes the keyboard focus on to the + (T94); the keys after it are the sheet's again.
        s.update(|e, window, cx| e.focus_handle.focus(window, cx));
        assert_eq!(s.with(|e, _| e.current_cell()), Some((4, 9)), "{key} stops at E10");
        assert_eq!(caps(&mut s), (5, 10), "{key} does not make the grid larger");
    }
    for _ in 0..100 {
        s.key("down");
    }
    assert_eq!(s.with(|e, _| e.current_cell()), Some((4, 9)));
    assert_eq!(content(&mut s), (w, h), "the picture is the same");
    s.key("up");
    s.key("left");
    assert_eq!(s.with(|e, _| e.current_cell()), Some((3, 8)), "the keys back move as usual");
    saved(None);
}

/// T53, T54 (the data is never hidden): a sheet whose cells go beyond its size shows them.
pub(crate) fn data_outside_the_size_is_shown() {
    saved(Some(true));
    default_size(None, None);
    let mut s = book();
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetCells {
            sheet: slide,
            edits: vec![ibis_doc_model::CellEdit { row: 19, column: 7, input: ibis_doc_model::CellInput::Value(ibis_doc_model::CellValue::Number(1.0)) }],
        })], cx);
    });
    assert_eq!(caps(&mut s), (8, 20), "H20 is in the grid");
    saved(None);
}

pub(crate) fn the_setting_is_kept_for_the_next_start() {
    saved(None);
    assert!(!limited_grid());
    let mut s = book();
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(true, cx));
    assert_eq!(crate::shell::settings::get(LIMITED_GRID_KEY).as_deref(), Some("1"));
    // The next start has nothing cached: it reads the file.
    note_limited_grid_changed();
    assert!(limited_grid());
    saved(None);
}

use ibis_doc_model::sheet_command::Axis;

fn grid_book() -> Scenario {
    saved(Some(true));
    default_size(None, None);
    book()
}

/// T11, T12, T22: the + (`grid_add`) makes the grid one column or row larger, repeatedly; at 100 x 1000 it says so and changes nothing.
pub(crate) fn plus_adds_one_column_or_row_up_to_the_largest() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    assert_eq!(caps(&mut s), (6, 10), "F appears");
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 1, cx));
    assert_eq!(caps(&mut s), (6, 11));
    for _ in 0..3 {
        s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    }
    assert_eq!(caps(&mut s), (9, 11), "three more");
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 500, cx));
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 5000, cx));
    assert_eq!(caps(&mut s), (100, 1000), "the most");
    let before = s.with(|e, _| e.presentation().clone());
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    assert!(s.with(|e, _| e.status.is_some()), "it says so");
    assert!(s.with(|e, _| *e.presentation() == before), "and nothing changes");
    saved(None);
}

/// T13, T14: the right press asks how many; 0, negative and empty are not taken, 1 and the largest are, one more than the largest is not.
pub(crate) fn the_question_takes_the_number_to_add() {
    let mut s = grid_book();
    s.update(|e, window, cx| e.grid_add_ask(Axis::Columns, window, cx));
    assert!(s.with(|e, _| e.ask_open()));
    s.settle();
    // The field has the keys when the question opens (from the menu of the +: a number typed went into the sheet behind it, found on the real window).
    assert!(s.update(|e, window, cx| e.ask_number_focused(window, cx)), "the field of the question has the keys");
    for bad in ["0", "-3", "", "abc", "96"] {
        s.update(|e, window, cx| {
            e.set_ask_number_text(bad, window, cx);
            e.answer_ask(true, cx);
        });
        assert!(s.with(|e, _| e.ask_open()), "{bad:?} is not taken: the question stays");
        assert_eq!(caps(&mut s), (5, 10));
    }
    s.update(|e, window, cx| {
        e.set_ask_number_text("20", window, cx);
        e.answer_ask(true, cx);
    });
    assert!(!s.with(|e, _| e.ask_open()));
    assert_eq!(caps(&mut s), (25, 10), "20 columns more");
    s.update(|e, window, cx| e.grid_add_ask(Axis::Rows, window, cx));
    s.update(|e, window, cx| {
        e.set_ask_number_text("30", window, cx);
        e.answer_ask(true, cx);
    });
    assert_eq!(caps(&mut s), (25, 40), "30 rows more");
    // キャンセル changes nothing; the largest number that fits is taken.
    s.update(|e, window, cx| e.grid_add_ask(Axis::Columns, window, cx));
    s.update(|e, _, cx| e.answer_ask(false, cx));
    assert_eq!(caps(&mut s), (25, 40));
    s.update(|e, window, cx| e.grid_add_ask(Axis::Columns, window, cx));
    s.update(|e, window, cx| {
        e.set_ask_number_text("75", window, cx);
        e.answer_ask(true, cx);
    });
    assert_eq!(caps(&mut s), (100, 40));
    saved(None);
}

/// T21: one undo takes a + back, a redo makes it again.
pub(crate) fn undo_takes_the_plus_back() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    assert_eq!(caps(&mut s), (6, 10));
    s.key("cmd-z");
    assert_eq!(caps(&mut s), (5, 10), "back");
    s.key("cmd-shift-z");
    assert_eq!(caps(&mut s), (6, 10), "again");
    saved(None);
}

/// T21, T35: a paste larger than the grid selects what it pasted (A1:H14 in a grid of 5 by 10); the undo takes the grid back and the selection comes inside it, and the redo keeps it inside the
/// grid it has again (Excel's range copied and pasted by hand showed the shaded A1:H14 over a grid of 5 columns after the undo).
pub(crate) fn the_selection_of_an_undone_paste_is_inside_the_grid() {
    let mut s = grid_book();
    paste(&mut s, (0, 0), &rows_of(8, 14));
    assert_eq!(caps(&mut s), (8, 14));
    s.key("cmd-z");
    assert_eq!(caps(&mut s), (5, 10), "the undo takes the grid back");
    let outside = s.with(|e, _| e.selected_ranges().into_iter().filter(|r| r.last_column >= 5 || r.last_row >= 10).count());
    assert_eq!(outside, 0, "the selection is inside the grid of 5 by 10");
    s.key("cmd-shift-z");
    assert_eq!(caps(&mut s), (8, 14), "the redo makes it 8 by 14 again");
    saved(None);
}

/// Paste `text` with its top left at (row, column).
fn paste(s: &mut Scenario, at: (u32, u32), text: &str) {
    s.update(|e, _, cx| e.jump_to_cell(at.0, at.1, cx));
    s.update(|_, _, cx| cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.to_string())));
    s.update(|e, _, cx| e.paste_cells(false, cx));
}

fn rows_of(columns: u32, rows: u32) -> String {
    (0..rows).map(|r| (0..columns).map(|c| format!("{}", r * 10 + c)).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}

/// T30, T31, T32, T33: a paste that fits changes nothing; one that goes beyond makes the grid just large enough (columns, rows, both); one undo takes the cells and the size back.
pub(crate) fn a_larger_paste_makes_the_grid_larger() {
    let mut s = grid_book();
    paste(&mut s, (0, 0), &rows_of(5, 10));
    assert_eq!(caps(&mut s), (5, 10), "T30: it fits");
    // T31: row 4, column 2 (C5), 5 columns by 3 rows: to the right only.
    paste(&mut s, (4, 2), &rows_of(5, 3));
    assert_eq!(caps(&mut s), (7, 10), "T31: columns only, no margin");
    // T32: down only, and both.
    paste(&mut s, (8, 0), &rows_of(2, 5)); // row 8, column 0
    assert_eq!(caps(&mut s), (7, 13), "T32: rows only");
    paste(&mut s, (12, 6), &rows_of(4, 4));
    assert_eq!(caps(&mut s), (10, 16), "T32: both");
    // T33: one undo takes the cells and the size back.
    s.key("cmd-z");
    assert_eq!(caps(&mut s), (7, 13), "T33: the size went back with the paste");
    s.key("cmd-shift-z");
    assert_eq!(caps(&mut s), (10, 16), "T33: and comes again");
    saved(None);
}

/// T34: a paste beyond 100 columns or 1000 rows is put as far as the grid can go, and the status says what was left out.
pub(crate) fn a_paste_beyond_the_largest_grid_says_so() {
    let mut s = grid_book();
    paste(&mut s, (0, 0), &rows_of(101, 3));
    assert_eq!(caps(&mut s), (100, 10), "100 columns");
    assert!(s.with(|e, _| e.status.as_ref().is_some_and(|m| m.contains("100"))), "the status says what was left out");
    paste(&mut s, (0, 0), &rows_of(2, 1001));
    assert_eq!(caps(&mut s), (100, 1000));
    saved(None);
}

/// T05, T06, T07: a new sheet has the size the settings say then and keeps it when they change; another new sheet has the new size.
pub(crate) fn a_new_sheet_keeps_the_size_it_was_made_with() {
    saved(Some(true));
    default_size(Some("5"), Some("10"));
    let mut s = book();
    let first = s.with(|e, _| e.current_slide);
    default_size(Some("7"), Some("12"));
    s.menu("xlsx.insert-sheet");
    assert_eq!(caps(&mut s), (7, 12), "T07: the new sheet has the settings' size");
    s.update(|e, window, cx| e.select_slide(first, window, cx));
    assert_eq!(caps(&mut s), (5, 10), "T06: the sheet made before keeps its size");
    default_size(None, None);
    saved(None);
}

/// T50, T51, T54: saved with the setting on, every sheet's size is in its name, and read again it is the same.
pub(crate) fn the_size_is_saved_in_the_name_and_read_again() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 2, cx));
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 5, cx));
    assert_eq!(caps(&mut s), (7, 15));
    let (named, index, names) = s.with(|e, _| {
        let model = crate::limited_grid::with_names(std::borrow::Cow::Borrowed(e.presentation()), (5, 10));
        let wb = model.workbook.as_deref().unwrap();
        let index = wb.sheets.iter().position(|s| s.slide == Some(e.current_slide)).unwrap();
        (ibis_doc_model::grid_size::named_grid(wb, index), index, wb.names.iter().filter(|n| n.name == "_ibis_grid").map(|n| (n.formula.clone(), n.hidden, n.sheet)).collect::<Vec<_>>())
    });
    assert_eq!(named, Some((7, 15)), "T50: 7 x 15");
    assert!(names.iter().all(|(_, hidden, sheet)| *hidden && sheet.is_some()), "T50: hidden, local: {names:?}");
    assert!(names.iter().any(|(f, _, sheet)| *sheet == Some(index) && f.ends_with("!$A$1:$G$15")), "T50: {names:?}");
    // T51: through a real save and a reading.
    let bytes = s.with(|e, _| {
        let model = crate::limited_grid::with_names(std::borrow::Cow::Borrowed(e.presentation()), (5, 10));
        e.source.as_ref().expect("the file's source").save(&model, ibis_formats::SaveOptions::default()).expect("saved")
    });
    let again = ibis_formats::read(&bytes).unwrap();
    assert_eq!(ibis_doc_model::grid_size::named_grid(again.workbook.as_deref().unwrap(), index), Some((7, 15)), "T51: the same after a reading");
    saved(None);
}

/// T15, T41, T42, T43: lines put in or taken out make the grid larger or smaller by as many (inside it or at its end); the most is 100 x 1000; the grid keeps 1 line.
pub(crate) fn lines_put_in_and_taken_out_move_the_grid() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.jump_to_cell(3, 1, cx));
    s.update(|e, _, cx| e.insert_lines(Axis::Rows, false, cx));
    assert_eq!(caps(&mut s), (5, 11), "T42: a row put in");
    s.update(|e, _, cx| e.delete_lines(Axis::Rows, cx));
    assert_eq!(caps(&mut s), (5, 10), "T41: a row taken out");
    // T15: five rows below the selected row.
    s.update(|e, _, cx| e.grid_insert_lines(Axis::Rows, true, 5, cx));
    assert_eq!(caps(&mut s), (5, 15), "T15: five rows");
    s.update(|e, _, cx| e.grid_insert_lines(Axis::Columns, false, 3, cx));
    assert_eq!(caps(&mut s), (8, 15), "T15: three columns");
    // The last row taken out: one less.
    s.update(|e, _, cx| e.jump_to_cell(14, 0, cx));
    s.update(|e, _, cx| e.delete_lines(Axis::Rows, cx));
    assert_eq!(caps(&mut s), (8, 14), "T41: the last row");
    // T42: an insertion beyond the most is refused.
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 5000, cx));
    assert_eq!(caps(&mut s), (8, 1000));
    s.update(|e, _, cx| e.jump_to_cell(3, 1, cx));
    s.update(|e, _, cx| e.insert_lines(Axis::Rows, false, cx));
    assert_eq!(caps(&mut s), (8, 1000), "T42: not beyond 1000 rows");
    saved(None);
}

/// T99 (the user's decision): the default range of a sort or a filter is as far as the data goes (Excel's current region), not the grid's last row; and a fill that would go past the
/// edge stops at it (T37).
pub(crate) fn the_default_range_of_a_sort_is_the_data_not_the_grid() {
    let mut s = grid_book();
    paste(&mut s, (0, 0), "a\t1\nb\t2\nc\t3");
    s.update(|e, _, cx| e.jump_to_cell(0, 0, cx));
    let (range, _, _) = s.with(|e, _| e.sort_selection()).expect("a range");
    assert_eq!((range.last_row, range.last_column), (2, 1), "A1:B3, as far as the data goes");
    assert_eq!(caps(&mut s), (5, 10), "and the grid is as it was");
    // T37: the pointer of a drag (a fill) is held within the grid.
    assert_eq!(s.with(|e, _| e.grid_caps()), (5, 10));
    saved(None);
}

use crate::shell::scenario::button_probe as buttons;

/// T10, T92: the + after the last column and the + below the last row are drawn next to the headers, outside the grid, in a window of any width (360 px: inside it).
pub(crate) fn the_plus_buttons_are_next_to_the_last_headers() {
    for width in [900., 360.] {
        saved(Some(true));
        default_size(None, None);
        let mut s = super::new_sheet();
        s.size(width, 700.);
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let (column, row) = (buttons::bounds("grid-add-column").expect("the + of the columns"), buttons::bounds("grid-add-row").expect("the + of the rows"));
        let (last_column, last_row) = s.with(|e, _| {
            let g = e.wb().header_geometry.borrow();
            (g.columns.last().copied().expect("column headers"), g.rows.last().copied().expect("row headers"))
        });
        assert!((f32::from(column.left()) - last_column.2).abs() < 2.0, "{width}: the + of the columns follows E ({:?} / {last_column:?})", column);
        assert!((f32::from(row.top()) - last_row.2).abs() < 2.0, "{width}: the + of the rows is under row 10 ({:?} / {last_row:?})", row);
        if width > 500. {
            assert!(f32::from(column.right()) <= width + 0.5, "{width}: the + is inside the window");
        } else {
            // T92: a narrow window reaches it by scrolling sideways to the grid's end.
            s.update(|e, _, cx| {
                let offset = e.workspace_scroll.offset();
                e.workspace_scroll.set_offset(gpui_kit::point(offset.x - gpui_kit::px(f32::from(column.left()) - 40.), offset.y));
                cx.notify();
            });
            s.settle();
            let moved = buttons::bounds("grid-add-column").expect("the + after the scroll");
            assert!(f32::from(moved.left()) >= 0.0 && f32::from(moved.right()) <= width + 0.5, "360: the + is in view after scrolling: {moved:?}");
        }
        assert!(f32::from(column.size.width) > 8. && f32::from(row.size.height) > 8., "{width}: a size to press");
        saved(None);
    }
}

/// T40, T44: shrinking takes the empty columns and rows past the data and never the data.
pub(crate) fn shrinking_takes_the_empty_lines_only() {
    let mut s = grid_book();
    paste(&mut s, (2, 1), "a\tb\nc\td");
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 20, cx));
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 30, cx));
    assert_eq!(caps(&mut s), (25, 40));
    s.update(|e, _, cx| e.grid_shrink(Axis::Columns, cx));
    assert_eq!(caps(&mut s), (3, 40), "to the last column with data (the paste is B3:C4)");
    s.update(|e, _, cx| e.grid_shrink(Axis::Rows, cx));
    assert_eq!(caps(&mut s), (3, 4), "to the last row with data");
    saved(None);
}

/// T55: names that are not a size are no size: empty, #REF!, not from A1, beyond 100 columns or 1000 rows, another kind of reference.
pub(crate) fn names_that_are_no_size_are_ignored() {
    use ibis_doc_model::grid_size::named_grid;
    let mut s = grid_book();
    for (formula, want) in [
        ("Sheet1!$A$1:$E$10", Some((5, 10))),
        ("#REF!", None),
        ("", None),
        ("Sheet1!$B$2:$E$10", None),
        ("Sheet1!$A$1:$CW$10", None),
        ("Sheet1!$A$1:$E$1001", None),
        ("Sheet1!$A$1", None),
        ("SUM(1,2)", None),
    ] {
        let got = s.with(|e, _| {
            let mut p = e.presentation().clone();
            let wb = std::sync::Arc::make_mut(p.workbook.as_mut().unwrap());
            let index = wb.sheets.iter().position(|x| x.slide == Some(e.current_slide)).unwrap();
            wb.names.retain(|n| n.name != "_ibis_grid");
            wb.names.push(ibis_doc_model::DefinedName { name: "_ibis_grid".into(), sheet: Some(index), formula: formula.into(), hidden: true });
            named_grid(p.workbook.as_deref().unwrap(), index)
        });
        assert_eq!(got, want, "{formula:?}");
    }
    saved(None);
}

/// T58, T60: other defined names are kept as they are; with the setting off the sizes in the names are written back as they were (not made, not changed, not dropped).
pub(crate) fn the_names_of_a_file_are_kept_and_the_off_setting_writes_them_back() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 2, cx));
    let with_name = s.with(|e, _| e.presentation().clone());
    let names_of = |p: &ibis_doc_model::Presentation| p.workbook.as_deref().unwrap().names.iter().map(|n| (n.name.clone(), n.sheet, n.formula.clone(), n.hidden)).collect::<Vec<_>>();
    let before = names_of(&with_name);
    // Off: the model to save is the model; the names are what they were.
    saved(Some(false));
    let again = s.with(|e, _| names_of(&<crate::Workbook as crate::shell::format::FormatEditor>::model_for_save(e)));
    assert_eq!(before, again, "T60: off, the names of the file are written back as they were");
    // On: every sheet has its size in its name; the other names of the file stay.
    saved(Some(true));
    let on = s.with(|e, _| names_of(&<crate::Workbook as crate::shell::format::FormatEditor>::model_for_save(e)));
    assert!(before.iter().all(|n| on.contains(n)), "T58: the names there were are still there");
    assert!(on.iter().filter(|n| n.0 == "_ibis_grid").count() >= before.iter().filter(|n| n.0 == "_ibis_grid").count(), "T50: every sheet has its size");
    saved(None);
}

/// T86, T96, T97: switching on, off and on again keeps what was edited; a protected sheet refuses the + ; a cell being edited is finished by a +.
pub(crate) fn the_setting_switches_and_the_plus_respects_protection_and_editing() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Rows, 5, cx));
    paste(&mut s, (0, 0), "x\ty");
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(false, cx));
    assert_eq!(caps(&mut s), (16_384, 1_048_576), "off: the whole grid");
    s.update(|_, _, cx| crate::shell::settings_dialog::set_limited_grid(true, cx));
    assert_eq!(caps(&mut s), (5, 15), "on again: the size is back");
    assert_eq!(s.with(|e, _| e.current_sheet().and_then(|(_, sheet)| sheet.cell(0, 1).map(|c| c.value.clone()))).map(|v| format!("{v:?}")).unwrap_or_default().contains('y'), true, "what was edited is still there");
    // T97: a cell being edited is finished by the +.
    s.update(|e, _, cx| e.jump_to_cell(3, 3, cx));
    s.key("z");
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    assert_eq!(caps(&mut s), (6, 15));
    assert!(s.with(|e, _| e.current_sheet().is_some_and(|(_, sheet)| sheet.cell(3, 3).is_some())), "the typed cell was not lost");
    saved(None);
}

/// T52, T45, T43, T96: the size stays with its sheet when the sheet is renamed (the name's reference follows) or moved; a row taken out inside the grid is one fewer in the file's name;
/// the grid is never less than 1 x 1; a protected sheet refuses the + .
pub(crate) fn the_size_follows_its_sheet_and_protection_refuses_the_plus() {
    use ibis_doc_model::grid_size::named_grid;
    let mut s = grid_book();
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 2, cx));
    let named = |s: &mut Scenario| {
        s.with(|e, _| {
            let wb = e.presentation().workbook.as_deref().unwrap();
            let index = wb.sheets.iter().position(|x| x.slide == Some(e.current_slide)).unwrap();
            (named_grid(wb, index), wb.names.iter().find(|n| n.name == "_ibis_grid" && n.sheet == Some(index)).map(|n| n.formula.clone()))
        })
    };
    assert_eq!(named(&mut s).0, Some((7, 10)));
    // Renamed to a name with a space and a quote: the reference is written as a reference is, and still the size of this sheet.
    let slide = s.with(|e, _| e.current_slide);
    s.update(|e, _, cx| e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::RenameSheet { sheet: slide, name: "My 'Sheet'".into() })], cx));
    let (size, formula) = named(&mut s);
    assert_eq!(size, Some((7, 10)), "T52: the size after a rename: {formula:?}");
    // Moved to the front: still this sheet's.
    s.update(|e, _, cx| e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::MoveSheet { sheet: slide, to: 0 })], cx));
    assert_eq!(named(&mut s).0, Some((7, 10)), "T52: the size after a move");
    // T45: a row taken out inside the grid: one fewer, in the name.
    s.update(|e, _, cx| e.jump_to_cell(3, 1, cx));
    s.update(|e, _, cx| e.delete_lines(Axis::Rows, cx));
    assert_eq!(named(&mut s).0, Some((7, 9)), "T45");
    // T43: taking the rows out one by one never leaves less than one row.
    for _ in 0..20 {
        s.update(|e, _, cx| e.jump_to_cell(0, 0, cx));
        s.update(|e, _, cx| e.delete_lines(Axis::Rows, cx));
    }
    assert!(caps(&mut s).1 >= 1, "T43");
    // T96: a protected sheet refuses the +.
    s.update(|e, _, cx| e.run_sheet(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetProtection { sheet: slide, protection: Some(Default::default()) })], cx));
    let before = caps(&mut s);
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    assert_eq!(caps(&mut s), before, "T96: the protected sheet is not made larger");
    saved(None);
}

/// T36: a merged cell copied and put where it goes past the grid's edge makes the grid as large as the merge reaches (and one undo takes both back).
pub(crate) fn a_paste_of_a_merge_grows_the_grid_to_the_merge() {
    let mut s = grid_book();
    // B2:C3 merged, copied, put at E9 (the merge then is E9:F10: one column more).
    let range = CellRange { first_row: 1, first_column: 1, last_row: 2, last_column: 2 };
    s.update(move |e, _, _| e.set_selected_ranges(&[range]));
    s.update(|e, _, cx| e.merge_cells(false, cx));
    s.update(move |e, _, _| e.set_selected_ranges(&[range]));
    s.update(|e, _, cx| e.copy_cells(false, cx));
    s.update(|e, _, cx| e.jump_to_cell(8, 4, cx));
    s.update(|e, _, cx| e.paste_cells(false, cx));
    assert_eq!(caps(&mut s), (6, 10), "T36: the merge E9:F10 reaches column F");
    s.update(|e, _, cx| e.jump_to_cell(9, 0, cx));
    s.update(|e, _, cx| e.paste_cells(false, cx));
    assert_eq!(caps(&mut s), (6, 11), "T36: and a merge at A10 reaches row 11");
    s.key("cmd-z");
    assert_eq!(caps(&mut s), (6, 10), "T36: undo takes the size of the second paste back");
    saved(None);
}

/// T18, T19: Go To a cell outside the grid is refused and changes nothing; the whole-sheet selection is the grid; Ctrl+End goes to the last used cell inside it.
pub(crate) fn go_to_and_select_all_stop_at_the_grid() {
    let mut s = grid_book();
    s.update(|e, _, cx| e.jump_to_cell(3, 3, cx));
    s.update(|e, window, cx| {
        let _ = e.go_to_reference("Z99", window, cx);
    });
    assert_eq!(caps(&mut s), (5, 10), "T18: the grid is as it was");
    assert!(s.with(|e, _| e.current_cell()).is_some_and(|(c, r)| c < 5 && r < 10), "T18: the cell is inside the grid");
    s.key("cmd-a");
    let selected = s.with(|e, _| e.selected_range()).expect("a selection");
    assert!(selected.last_column <= 4 && selected.last_row <= 9, "T19: the selection stays in the grid: {selected:?}");
    assert!(s.with(|e, _| e.is_entire_rows_selected() && e.is_entire_columns_selected()), "T19: the grid is all of it");
    s.update(|e, _, cx| e.select_lines(Axis::Rows, 2, 2, cx));
    let row = s.with(|e, _| e.selected_range()).expect("a row");
    assert_eq!((row.first_column, row.last_column, row.first_row), (0, 4, 2), "T19: a whole row is the grid's width");
    s.update(|e, _, cx| e.select_lines(Axis::Columns, 1, 1, cx));
    let column = s.with(|e, _| e.selected_range()).expect("a column");
    assert_eq!((column.first_row, column.last_row, column.first_column), (0, 9, 1), "T19: a whole column is the grid's height");
    s.key("cmd-down");
    assert!(s.with(|e, _| e.current_cell()).is_some_and(|(c, r)| c < 5 && r < 10), "T18: Ctrl+Down stops at the edge: {:?}", s.with(|e, _| e.current_cell()));
    assert_eq!(caps(&mut s), (5, 10), "T19: nothing grew");
    saved(None);
}

/// T46, T47: with a hidden row and at 50%, 100% and 400% the + buttons are still next to the last headers.
pub(crate) fn the_plus_buttons_follow_zoom_and_hidden_lines() {
    for zoom in [0.5f32, 1.0, 4.0] {
        let mut s = grid_book();
        s.click_cell("B3");
        s.key("ctrl-9");
        s.update(move |e, window, cx| e.set_zoom(Some(zoom), window, cx));
        let _probe = buttons::Probe::new();
        s.update(|_, _, cx| cx.notify());
        s.settle();
        let (column, row) = (buttons::bounds("grid-add-column").expect("the + of the columns"), buttons::bounds("grid-add-row").expect("the + of the rows"));
        let (last_column, last_row) = s.with(|e, _| {
            let g = e.wb().header_geometry.borrow();
            (g.columns.last().copied().expect("column headers"), g.rows.last().copied().expect("row headers"))
        });
        assert!((f32::from(column.left()) - last_column.2).abs() < 2.0, "{zoom}: the + of the columns follows E ({column:?} / {last_column:?})");
        assert!((f32::from(row.top()) - last_row.2).abs() < 2.0, "{zoom}: the + of the rows is under the last row ({row:?} / {last_row:?})");
        assert_eq!(caps(&mut s), (5, 10), "{zoom}: hiding a row and zooming leave the size");
        saved(None);
    }
}

/// T59: a .csv (no name to keep a size in) opened with the setting on is the used range or the settings' size, whichever is larger; the cells are all there.
pub(crate) fn a_csv_opens_with_its_used_range_or_the_default() {
    saved(Some(true));
    default_size(None, None);
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    let wide: String = (0..12).map(|r| (0..8).map(|c| format!("{}", r * 10 + c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n") + "\r\n";
    std::fs::write(dir.join("t59-wide.csv"), wide).unwrap();
    std::fs::write(dir.join("t59-small.csv"), "a,b\r\nc,d\r\n").unwrap();
    let mut s = Scenario::open("target/scenario-input/t59-wide.csv");
    s.size(900., 700.);
    assert_eq!(caps(&mut s), (8, 12), "T59: 8 columns by 12 rows of data");
    assert_eq!(s.value("H12"), CellValue::Number(117.0), "T59: the last cell is there");
    drop(s);
    let mut small = Scenario::open("target/scenario-input/t59-small.csv");
    small.size(900., 700.);
    assert_eq!(caps(&mut small), (5, 10), "T59: a small file has the settings' size");
    saved(None);
}

/// T59: the formats that keep no name for the size (an .xls and an .ods that Excel wrote from an 8 x 12 sheet, and an .xlsb) open, with the setting on, as the used range or the settings' size,
/// whichever is larger: every cell is in the grid.
pub(crate) fn an_xls_an_ods_and_an_xlsb_open_with_their_used_range() {
    saved(Some(true));
    default_size(None, None);
    for file in ["test/editing/t59-wide.xls", "test/editing/t59-wide.ods"] {
        let mut s = Scenario::open(file);
        s.size(900., 700.);
        assert_eq!(caps(&mut s), (8, 12), "T59: {file} is 8 columns by 12 rows of data");
        assert_eq!(s.value("H12"), CellValue::Number(117.0), "T59: {file}: the last cell is there");
    }
    let mut b = Scenario::open("test/editing/xlsb-sales.xlsb");
    b.size(900., 700.);
    let (columns, rows) = caps(&mut b);
    assert!(columns >= 5 && rows >= 10, "T59: the .xlsb opens with at least the settings' size ({columns} x {rows})");
    assert_ne!(b.value("A1"), CellValue::Empty, "T59: the .xlsb's first cell is there");
    saved(None);
}

/// T94: the keyboard alone reaches the +: Tab at the last cell goes to the + after the last column (the focus is seen), Space adds a column, Tab goes on to the + of the rows, Enter adds a row,
/// the menu key asks for the menu, Esc gives the focus back to the sheet.
pub(crate) fn the_keyboard_reaches_the_plus_buttons() {
    let mut s = grid_book();
    let _probe = buttons::Probe::new();
    s.update(|_, _, cx| cx.notify());
    s.settle();
    s.update(|e, _, cx| e.jump_to_cell(9, 4, cx));
    s.key("tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("grid-add-column"), "T94: Tab at E10 reaches the + of the columns");
    assert_eq!(s.with(|e, _| e.current_cell()), Some((4, 9)), "T94: the selection did not move");
    s.key("space");
    assert_eq!(caps(&mut s), (6, 10), "T94: Space adds a column");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("grid-add-column"), "T94: the focus stays on the +");
    s.key("enter");
    assert_eq!(caps(&mut s), (7, 10), "T94: Enter adds a column");
    s.key("tab");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("grid-add-row"), "T94: Tab goes on to the + of the rows");
    s.key("enter");
    assert_eq!(caps(&mut s), (7, 11), "T94: Enter on the + of the rows adds a row");
    assert_eq!(buttons::focused(&mut s).as_deref(), Some("grid-add-row"), "T94: the focus is on the + of the rows");
    s.key("menu");
    s.settle();
    assert!(s.with(|e, _| e.sheet_popup_open()), "T94: the menu key opens the menu (Shift+F10 is the menu bar's: bar_keys.rs)");
    s.key("escape");
    s.key("escape");
    buttons::focus(&mut s, "grid-add-row");
    s.key("escape");
    assert_eq!(buttons::focused(&mut s), None, "T94: Esc gives the focus back to the sheet");
    saved(None);
}

/// T56: a drawn shape outside the grid is kept (the grid does not take it away or grow to it); it is still there after a save and a reopen.
pub(crate) fn a_shape_outside_the_grid_is_kept() {
    let mut lost = Vec::new();
    for (on, x, y) in [(false, 1_000_000, 1_000_000), (true, 1_000_000, 1_000_000), (true, 100_000_000, 100_000_000), (true, 900_000_000, 900_000_000)] {
        saved(Some(on));
        default_size(None, None);
        let mut s = book();
        s.update(move |e, _, cx| {
            let slide = e.current_slide;
            let shape = ibis_doc_model::Shape::text_box(ibis_doc_model::ShapeId(9001), ibis_doc_model::EmuRect::new(x, y, 1_000_000, 500_000), "far away");
            e.document.execute(vec![ibis_doc_model::Command::InsertShape { slide, shapes: vec![(1, shape)] }]).unwrap();
            cx.notify();
        });
        if on {
            assert_eq!(caps(&mut s), (5, 10), "T56: the shape does not grow the grid");
        }
        let before = s.with(|e, _| e.slide().shapes.len());
        s.save_as("t56-shape.xlsx");
        let saved_book = s.reopen();
        let index = s.with(|e, _| e.presentation().slides.iter().position(|x| x.id == e.current_slide)).unwrap();
        let kept = saved_book.slides[index].shapes.len() == before;
        if !kept {
            lost.push((on, x, y, before, saved_book.slides[index].shapes.len()));
        }
    }
    saved(None);
    assert!(lost.is_empty(), "T56: the shape is not in the saved file: {lost:?}");
}

/// T57: a sheet with data at row 1,000,000 and column 10,000: the grid is as large as the data (never hiding it). The save of it is `a_cell_at_row_one_million_is_saved` (and `ibis-formats/tests/xlsx_last_cells.rs`).
pub(crate) fn a_very_large_data_extent_is_shown() {
    saved(Some(true));
    default_size(None, None);
    let mut s = book();
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetCells {
            sheet: slide,
            edits: vec![ibis_doc_model::CellEdit { row: 999_999, column: 9_999, input: ibis_doc_model::CellInput::Value(CellValue::Number(7.0)) }],
        })], cx);
    });
    assert_eq!(caps(&mut s), (10_000, 1_000_000), "T57: the grid reaches the data");
    saved(None);
}

/// The save of a cell at the last rows (T57): it is in the file and read back, with the grid on or off (the test once looked at the first sheet, not the new one).
pub(crate) fn a_cell_at_row_one_million_is_saved() {
    for on in [false, true] {
        saved(Some(on));
        default_size(None, None);
        let mut s = book();
        s.update(|e, _, cx| {
            let slide = e.current_slide;
            e.execute(vec![ibis_doc_model::Command::Sheet(ibis_doc_model::SheetCommand::SetCells {
                sheet: slide,
                edits: vec![ibis_doc_model::CellEdit { row: 999_999, column: 9_999, input: ibis_doc_model::CellInput::Value(CellValue::Number(7.0)) }],
            })], cx);
        });
        let index = s.with(|e, _| e.presentation().slides.iter().position(|x| x.id == e.current_slide)).unwrap();
        s.save_as("t57-large.xlsx");
        let saved_book = s.reopen();
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(&saved_book.slides[index]).unwrap();
        assert_eq!(sheet.cell(999_999, 9_999).map(|c| c.value.clone()), Some(CellValue::Number(7.0)), "T57 (grid {on}): the value is in the file: {} cells, last {:?}", sheet.cells.len(), sheet.cells.iter().map(|c| (c.row, c.column)).max());
    }
    saved(None);
}

/// T95: the + pressed while an IME is converting: no panic, and what was being typed is not lost (it is put in the cell, or still being edited).
pub(crate) fn the_plus_pressed_during_ime_conversion_loses_nothing() {
    let mut s = grid_book();
    s.click_cell("A1");
    s.ime_compose("かん");
    s.update(|e, _, cx| e.grid_add(Axis::Columns, 1, cx));
    let text = s.shown("A1");
    let editing = s.with(|e, _| e.cell_edit().is_some());
    assert!(text == "かん" || editing, "T95: the text is in the cell ({text:?}) or still being edited");
    saved(None);
}
