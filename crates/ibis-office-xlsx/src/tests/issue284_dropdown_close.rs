// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #284 (1): a validation list opened and left by the wheel or a click outside it closes without a check and without entering
//! anything, and the same wheel scrolls the sheet, the same click selects the cell clicked (Excel 365, measured 2026-12-05). Design:
//! `tasks/doc/test-design/issue-284-dropdown-close.md` (D1-D14).
//!
//! The book: A1 item5 (the error shown, stop), A2 item6 (no error shown), A3 empty (blanks not ignored, stop); the three are lists of item1 to item30.
use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use gpui_kit::*;
use ibis_doc_model::{CellRange, CellValue, Command, SheetCommand, Validation};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::issue284_d1_d2_d3_wheel_outside_the_open_list_closes_it_and_scrolls_the_sheet", d1_d2_d3_wheel_outside),
        ("xlsx::issue284_d4_wheel_up_at_the_top_keeps_the_list_open", d4_wheel_up_at_the_top),
        ("xlsx::issue284_d5_wheel_over_the_list_scrolls_only_the_list", d5_wheel_over_the_list),
        ("xlsx::issue284_d6_d7_one_click_on_another_cell_closes_the_list_and_selects_it", d6_d7_click_outside),
        ("xlsx::issue284_d8_clicks_on_headers_and_the_own_cell_close_quietly", d8_headers_and_own_cell),
        ("xlsx::issue284_d8_a_click_outside_the_sheet_closes_quietly", d8_outside_the_sheet),
        ("xlsx::issue284_d9_a_highlighted_item_is_not_entered_when_the_list_is_dismissed", d9_highlighted_not_entered),
        ("xlsx::issue284_d10_choosing_an_item_still_enters_it", d10_choosing_enters),
        ("xlsx::issue284_d11_every_way_of_opening_the_list_closes_the_same_way", d11_every_way_of_opening),
        ("xlsx::issue284_d12_typing_then_clicking_outside_is_still_checked", d12_typed_is_checked),
        ("xlsx::issue284_w2_typed_start_of_an_item_then_a_click_outside_enters_the_first_match", w2_typed_prefix_then_click),
        ("xlsx::issue284_d13_dismissing_the_list_adds_nothing_to_undo", d13_nothing_to_undo),
        ("xlsx::issue284_d14_zoom_and_frozen_panes", d14_zoom_and_frozen),
    ]
}

const ITEMS: usize = 30;

fn book() -> Scenario {
    let mut s = super::new_sheet();
    s.size(1200., 800.);
    for (cell, text) in [("A1", "item5"), ("A2", "item6")] {
        s.click_cell(cell);
        s.enter(text, "enter");
    }
    s.update(|e, _, cx| {
        let list = (1..=ITEMS).map(|i| format!("item{i}")).collect::<Vec<_>>().join(",");
        let mut commands = Vec::new();
        for (row, error) in [(0, true), (1, false), (2, true)] {
            let rule = Validation {
                ranges: vec![CellRange { first_row: row, last_row: row, first_column: 0, last_column: 0 }],
                kind: "list".into(),
                operator: "between".into(),
                formula1: Some(format!("\"{list}\"")),
                allow_blank: false,
                dropdown: true,
                error: error.then(|| ("stop".into(), String::new(), String::new())),
                ..Default::default()
            };
            commands.push(Command::Sheet(SheetCommand::SetValidation { sheet: e.current_slide, ranges: rule.ranges.clone(), rule: Some(rule) }));
        }
        e.run_sheet(commands, cx);
    });
    s
}

fn open(s: &mut Scenario) -> bool {
    s.with(|e, _| e.wb().validation_choices.is_some())
}

/// The ▼ beside the selected cell (`sheet_ui`: outside the cell's right end, at its bottom).
fn button(s: &mut Scenario, row: u32) -> Point<Pixels> {
    s.with(move |e, _| {
        let b = e.validation_cell_bounds(0, row).unwrap();
        let side = f32::from(b.size.height).clamp(12., 20.);
        point(b.right() + px(1. + side / 2.), b.bottom() - px(side / 2.))
    })
}

fn click_at(s: &mut Scenario, at: Point<Pixels>) {
    s.dispatch(vec![
        PlatformInput::MouseMove(MouseMoveEvent { position: at, ..Default::default() }),
        PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, click_count: 1, ..Default::default() }),
        PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, click_count: 1, ..Default::default() }),
    ]);
}

#[derive(Clone, Copy)]
enum Opening {
    Button,
    AltDown,
    Menu,
}

/// Select `cell` (A1, A2, A3) and open its list.
fn open_list(s: &mut Scenario, cell: &str, how: Opening) {
    s.click_cell(cell);
    let row = cell[1..].parse::<u32>().unwrap() - 1;
    match how {
        Opening::Button => {
            let at = button(s, row);
            click_at(s, at);
        }
        Opening::AltDown => s.key("alt-down"),
        Opening::Menu => s.update(|e, w, cx| e.pick_from_drop_down_list(w, cx)),
    }
    assert!(open(s), "{cell}: the list is open");
}

fn quiet(s: &mut Scenario, what: &str) {
    assert!(!open(s), "{what}: the list is closed");
    assert!(s.with(|e, _| e.wb().validation_rejected.is_none() && e.wb().validation_warning.is_none()), "{what}: no message");
    assert!(s.with(|e, _| e.cell_edit().is_none()), "{what}: the cell is not being edited");
}

fn top(s: &mut Scenario) -> (f32, f32) {
    s.with(|e, _| {
        let o = e.workspace_scroll.offset();
        (f32::from(o.x), f32::from(o.y))
    })
}

fn wheel(s: &mut Scenario, at: (f32, f32), dx: f32, dy: f32) {
    let position = point(px(at.0), px(at.1));
    s.dispatch(vec![PlatformInput::ScrollWheel(ScrollWheelEvent { position, delta: ScrollDelta::Pixels(point(px(dx), px(dy))), ..Default::default() })]);
}

fn far_cell(s: &mut Scenario) -> (f32, f32) {
    let c = s.with(|e, _| e.cell_center(5, 11).unwrap());
    (f32::from(c.x), f32::from(c.y))
}

fn expected(cell: &str) -> CellValue {
    match cell {
        "A1" => CellValue::Text("item5".into()),
        "A2" => CellValue::Text("item6".into()),
        _ => CellValue::Empty,
    }
}

/// The scroll of the same wheel with no list open (from the top).
fn plain_scroll(dx: f32, dy: f32) -> (f32, f32) {
    let mut s = book();
    s.click_cell("A1");
    let at = far_cell(&mut s);
    let before = top(&mut s);
    wheel(&mut s, at, dx, dy);
    let after = top(&mut s);
    (after.0 - before.0, after.1 - before.1)
}

/// D1, D2, D3: the wheel over F12 (outside the list) closes it quietly and scrolls the sheet as it does with no list open.
fn d1_d2_d3_wheel_outside() {
    for (dx, dy) in [(0.0, -60.0), (0.0, -180.0), (-200.0, 0.0)] {
        let plain = plain_scroll(dx, dy);
        assert!(plain != (0.0, 0.0), "the wheel ({dx}, {dy}) scrolls the sheet with no list");
        for cell in ["A1", "A2", "A3"] {
            let mut s = book();
            open_list(&mut s, cell, Opening::Button);
            let at = far_cell(&mut s);
            let before = top(&mut s);
            wheel(&mut s, at, dx, dy);
            let after = top(&mut s);
            quiet(&mut s, &format!("D1 {cell} wheel ({dx}, {dy})"));
            assert_eq!((after.0 - before.0, after.1 - before.1), plain, "D1 {cell}: the same wheel scrolls the sheet as much as with no list");
            assert_eq!(s.value(cell), expected(cell), "D1 {cell}: the value is as it was");
            assert_eq!(s.selected(), cell, "D1 {cell}: the cell stays selected");
        }
    }
}

/// D4: at the top, the wheel turned up cannot scroll the sheet: the list stays open.
fn d4_wheel_up_at_the_top() {
    let mut s = book();
    open_list(&mut s, "A1", Opening::Button);
    let at = far_cell(&mut s);
    let before = top(&mut s);
    wheel(&mut s, at, 0.0, 60.0);
    assert!(open(&mut s), "D4: the list stays open");
    assert_eq!(top(&mut s), before, "D4: the sheet does not move");
    assert_eq!(s.value("A1"), expected("A1"));
}

/// D5: the wheel over the list scrolls the list only (0.8.10).
fn d5_wheel_over_the_list() {
    let mut s = book();
    open_list(&mut s, "A1", Opening::Button);
    let list = s.with(|e, _| e.wb().validation_choices.as_ref().unwrap().bounds.get().expect("the list is laid out"));
    let before = top(&mut s);
    let c = list.center();
    wheel(&mut s, (f32::from(c.x), f32::from(c.y)), 0.0, -60.0);
    assert!(open(&mut s), "D5: the list stays open");
    assert_eq!(top(&mut s), before, "D5: the sheet does not move");
    assert!(s.with(|e, _| e.wb().validation_choices.as_ref().unwrap().scroll.offset().y) < px(0.), "D5: the list scrolls");
}

/// D6, D7: one click on D8 closes the list quietly and selects D8, whatever the rule's error and the blank setting.
fn d6_d7_click_outside() {
    for cell in ["A1", "A2", "A3"] {
        let mut s = book();
        open_list(&mut s, cell, Opening::Button);
        let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
        click_at(&mut s, d8);
        quiet(&mut s, &format!("D6 {cell}"));
        assert_eq!(s.selected(), "D8", "D6 {cell}: one click selects D8");
        assert_eq!(s.value(cell), expected(cell), "D6 {cell}: the value is as it was");
    }
}

/// D8: the own cell, the column header C and the row header 10 close the list quietly.
fn d8_headers_and_own_cell() {
    let mut s = book();
    open_list(&mut s, "A1", Opening::Button);
    let own = s.with(|e, _| e.cell_center(0, 0).unwrap());
    click_at(&mut s, own);
    quiet(&mut s, "D8 own cell");
    assert_eq!(s.selected(), "A1", "D8: the own cell stays selected");
    drop(s);
    for header in ["C", "10"] {
        let mut s = book();
        open_list(&mut s, "A3", Opening::Button);
        let (x, y) = s.header(header);
        click_at(&mut s, point(px(x), px(y)));
        quiet(&mut s, &format!("D8 header {header}"));
        assert_eq!(s.value("A3"), CellValue::Empty, "D8 header {header}: A3 stays empty");
    }
}

/// D8 (R6), W1 on Windows: a press outside the sheet, on the window's own bars (a blank spot of the menu bar, the status bar), closes the list too, quietly, and
/// leaves the value and the selection as they were (Excel 365 closes its list there; before, the list stayed open: only the cells and the headers closed it).
fn d8_outside_the_sheet() {
    for (what, at) in [("the status bar", 0), ("the menu bar", 1)] {
        let mut s = book();
        open_list(&mut s, "A1", Opening::Button);
        let (point_at, inside) = s.update(move |e, w, _| {
            let size = w.viewport_size();
            let p = if at == 0 { point(size.width / 2., size.height - px(6.)) } else { point(size.width - px(300.), px(50.)) };
            (p, e.workspace_bounds.is_some_and(|b| b.contains(&p)))
        });
        assert!(!inside, "{what}: the point is outside the sheet");
        click_at(&mut s, point_at);
        quiet(&mut s, &format!("D8 {what}"));
        assert_eq!(s.value("A1"), expected("A1"), "D8 {what}: A1 as it was");
        assert_eq!(s.selected(), "A1", "D8 {what}: A1 stays selected");
    }
}

/// D9: ↓ three times moves the highlight only: a click outside, the wheel outside and Esc leave the value as it was.
fn d9_highlighted_not_entered() {
    for how in 0..3 {
        let mut s = book();
        open_list(&mut s, "A1", Opening::Button);
        for _ in 0..3 {
            s.key("down");
        }
        match how {
            0 => {
                let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
                click_at(&mut s, d8);
            }
            1 => {
                let at = far_cell(&mut s);
                wheel(&mut s, at, 0.0, -60.0);
            }
            _ => s.key("escape"),
        }
        quiet(&mut s, &format!("D9 way {how}"));
        assert_eq!(s.value("A1"), expected("A1"), "D9 way {how}: the highlighted item is not entered");
    }
}

/// D10: an item clicked, or ↓ and Enter, is entered (with the stop rule, no message).
fn d10_choosing_enters() {
    let mut s = book();
    open_list(&mut s, "A1", Opening::Button);
    let list = s.with(|e, _| e.wb().validation_choices.as_ref().unwrap().bounds.get().unwrap());
    // The 9th item (item9): rows of 28 px (`dropdown_list::ROW_HEIGHT`, a mouse) under the list's border and padding of 6.
    click_at(&mut s, point(list.left() + px(20.), list.top() + px(1. + 6. + 28. * 8.5)));
    assert!(!open(&mut s));
    assert_eq!(s.value("A1"), CellValue::Text("item9".into()), "D10: the item clicked is entered");
    assert!(s.with(|e, _| e.wb().validation_rejected.is_none()));
    drop(s);
    let mut s = book();
    open_list(&mut s, "A2", Opening::AltDown);
    s.key("down");
    s.key("enter");
    assert!(!open(&mut s));
    assert_ne!(s.value("A2"), expected("A2"), "D10: ↓ and Enter enter the item the keys are on");
}

/// D11: the ▼, Alt+↓ and the context menu's 「ドロップダウン リストから選択」 open the same list, which closes the same way (D1, D6).
fn d11_every_way_of_opening() {
    for how in [Opening::Button, Opening::AltDown, Opening::Menu] {
        let mut s = book();
        open_list(&mut s, "A3", how);
        let at = far_cell(&mut s);
        wheel(&mut s, at, 0.0, -60.0);
        quiet(&mut s, "D11 wheel");
        drop(s);
        let mut s = book();
        open_list(&mut s, "A3", how);
        let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
        click_at(&mut s, d8);
        quiet(&mut s, "D11 click");
        assert_eq!(s.selected(), "D8");
        assert_eq!(s.value("A3"), CellValue::Empty);
    }
}

/// D12: text typed into the cell (F2, zzz) and a click outside is the ordinary commit: it is checked, and the stop rule refuses it.
fn d12_typed_is_checked() {
    let mut s = book();
    s.click_cell("A1");
    s.key("f2");
    s.type_text("zzz");
    let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
    click_at(&mut s, d8);
    assert!(s.with(|e, _| e.wb().validation_rejected.is_some()), "D12: the typed value is checked and refused");
    assert_eq!(s.value("A1"), expected("A1"));
}

/// W2 (Excel 365, measured on the screen 2026-12-06): typed into the cell (no F2) and left by a click on D8. When what is typed begins one of
/// the items (any case), the list opens with those items, and the click enters the first of them, with no message, and selects D8 ("ite" and
/// "ITE" give item1, "item2" item2); when it begins none ("m2", "tem3", "zzz"), no list, the typed text is checked and the stop rule refuses it.
fn w2_typed_prefix_then_click() {
    for (typed, entered) in [("ite", Some("item1")), ("ITE", Some("item1")), ("item2", Some("item2")), ("m2", None), ("tem3", None), ("zzz", None)] {
        let mut s = book();
        s.click_cell("A1");
        s.type_text(typed);
        let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
        click_at(&mut s, d8);
        match entered {
            Some(item) => {
                assert!(s.with(|e, _| e.wb().validation_rejected.is_none() && e.wb().validation_warning.is_none()), "W2 {typed}: no message");
                assert_eq!(s.value("A1"), CellValue::Text(item.into()), "W2 {typed}: the first item it begins is entered");
                assert_eq!(s.selected(), "D8", "W2 {typed}: the click selects D8");
                assert!(!open(&mut s), "W2 {typed}: the list is closed");
            }
            None => {
                assert!(s.with(|e, _| e.wb().validation_rejected.is_some()), "W2 {typed}: the typed text is checked and refused");
                assert_eq!(s.value("A1"), expected("A1"), "W2 {typed}: the value as it was");
            }
        }
    }
}

/// D13: closing the list adds nothing to undo: Ctrl+Z after it takes back the entry made before.
fn d13_nothing_to_undo() {
    let mut s = book();
    s.click_cell("C1");
    s.enter("x", "enter");
    open_list(&mut s, "A1", Opening::Button);
    let at = far_cell(&mut s);
    wheel(&mut s, at, 0.0, -60.0);
    open_list(&mut s, "A1", Opening::Button);
    let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
    click_at(&mut s, d8);
    s.key("cmd-z");
    assert_eq!(s.value("C1"), CellValue::Empty, "D13: undo takes back the entry before the list");
    assert_eq!(s.value("A1"), expected("A1"));
}

/// D14: at 200 % and with row 1 frozen, the same as D1 and D6 (the pane below scrolls).
fn d14_zoom_and_frozen() {
    let mut s = book();
    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    s.click_cell("A2");
    s.menu("xlsx.freeze-top-row");
    open_list(&mut s, "A3", Opening::Button);
    let at = far_cell(&mut s);
    let before = top(&mut s);
    wheel(&mut s, at, 0.0, -60.0);
    quiet(&mut s, "D14 wheel");
    assert_ne!(top(&mut s), before, "D14: the pane below scrolls");
    drop(s);
    let mut s = book();
    s.update(|e, w, cx| e.set_zoom(Some(2.0), w, cx));
    open_list(&mut s, "A3", Opening::Button);
    let d8 = s.with(|e, _| e.cell_center(3, 7).unwrap());
    click_at(&mut s, d8);
    quiet(&mut s, "D14 click");
    assert_eq!(s.selected(), "D8");
}
