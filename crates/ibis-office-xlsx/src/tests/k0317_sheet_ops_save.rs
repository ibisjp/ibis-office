// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0317 (design: tasks/doc/test-design/K0317.md), on the screen: the operations on sheets by their menu items and by typing in a cell, saved and opened again.

use super::*;

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0317_u01_add_change_an_old_sheet_hide_it_save", u01 as fn()),
        ("xlsx::k0317_u02_two_operations_starting_with_add", || pairs("add")),
        ("xlsx::k0317_u03_two_operations_starting_with_delete", || pairs("delete")),
        ("xlsx::k0317_u04_two_operations_starting_with_rename", || pairs("rename")),
        ("xlsx::k0317_u05_two_operations_starting_with_move", || pairs("move")),
        ("xlsx::k0317_u06_two_operations_starting_with_copy", || pairs("copy")),
        ("xlsx::k0317_u07_two_operations_starting_with_cell", || pairs("cell")),
        ("xlsx::k0317_u08_two_operations_starting_with_hide", || pairs("hide")),
        ("xlsx::k0317_u09_two_operations_starting_with_show", || pairs("show")),
    ]
}

/// None now (K0328, the one that was, is fixed).
pub(crate) fn ignored() -> Vec<(&'static str, fn())> {
    Vec::new()
}

const OPS: [&str; 8] = ["add", "delete", "rename", "move", "copy", "cell", "hide", "show"];
const FILE: &str = "test/fixtures/k0318-hidden-sheets/hidden.xlsx";

/// Every sheet, the hidden ones too: its name, its state and its cells (place, value, formula).
type Book = Vec<(String, String, Vec<(u32, u32, String, Option<String>)>)>;

fn book_of(p: &ibis_doc_model::Presentation) -> Book {
    let wb = p.workbook.as_ref().expect("a workbook");
    wb.sheets
        .iter()
        .map(|w| {
            let sheet = w.slide.and_then(|id| p.slides.iter().find(|s| s.id == id)).and_then(sheet_of_slide).or(w.hidden.as_ref());
            let mut cells = Vec::new();
            for row in 0..12 {
                for column in 0..8 {
                    if let Some(c) = sheet.and_then(|s| s.cell(row, column)).filter(|c| !c.value.is_empty() || c.formula.is_some()) {
                        cells.push((row, column, format!("{:?}", c.value), sheet.and_then(|s| s.visible_formula(c)).map(|f| f.to_string())));
                    }
                }
            }
            (w.name.clone(), format!("{:?}", w.state), cells)
        })
        .collect()
}

fn book(s: &mut Scenario) -> Book {
    s.with(|e, _| book_of(e.presentation()))
}

/// `false`: there is nothing to do (no sheet is hidden).
fn step(s: &mut Scenario, op: &str, n: usize) -> bool {
    let before = book(s);
    let hidden = before.iter().filter(|b| b.1 == "Hidden").count();
    match op {
        "add" => s.menu("xlsx.insert-sheet"),
        "delete" => {
            // Deleting asks first (K0019): yes.
            s.menu("xlsx.delete-sheet");
            s.update(|e, _, cx| e.answer_ask(true, cx));
        }
        "rename" => {
            s.menu("xlsx.rename-sheet");
            s.key("cmd-a");
            s.enter(&format!("Named {n}"), "enter");
        }
        "move" => {
            // To the last place, or to the first when it is there.
            let last = s.with(|e, _| e.presentation().slides.last().map(|x| x.id) == Some(e.current_slide));
            s.menu(if last { "xlsx.move-sheet-first" } else { "xlsx.move-sheet-last" });
        }
        "copy" => s.menu("xlsx.duplicate-sheet"),
        "cell" => {
            s.click_cell("B2");
            s.enter(&(1000 + n).to_string(), "enter");
        }
        "hide" => s.menu("xlsx.hide-sheet"),
        // One hidden sheet is shown by its own item, more by the item that shows them all.
        "show" if hidden == 0 => return false,
        "show" => s.menu(if hidden == 1 { "xlsx.unhide-sheet" } else { "xlsx.unhide-all-sheets" }),
        _ => unreachable!(),
    }
    assert_ne!(book(s), before, "{op} changes the workbook");
    true
}

fn saved(s: &mut Scenario, what: &str) {
    let now = book(s);
    s.save_as("saved.xlsx");
    let read = book_of(&s.reopen());
    assert_eq!(read, now, "{what}: opened again");
}

fn run(ops: &[&str]) {
    let mut s = Scenario::open(FILE);
    // `Two`, the second sheet shown.
    s.page(2);
    let base = book(&mut s);
    let steps = ops.iter().enumerate().filter(|(n, op)| step(&mut s, op, *n)).count();
    let done = book(&mut s);
    saved(&mut s, &format!("{ops:?}"));
    for _ in 0..steps {
        s.key("cmd-z");
    }
    assert_eq!(book(&mut s), base, "{ops:?}: undone");
    saved(&mut s, &format!("{ops:?} undone"));
    for _ in 0..steps {
        s.key("cmd-shift-z");
    }
    assert_eq!(book(&mut s), done, "{ops:?}: done again");
    saved(&mut s, &format!("{ops:?} done again"));
}

/// U01: the reported order: a sheet added, back to the old sheet, a cell of it changed, that sheet hidden.
fn u01() {
    let mut s = Scenario::open(FILE);
    s.page(2);
    let old = s.with(|e, _| e.slide().name.clone()).unwrap();
    s.menu("xlsx.insert-sheet");
    let at = s.with(|e, _| e.presentation().slides.iter().position(|x| x.name.as_deref() == Some(&old))).unwrap();
    s.page(at + 1);
    step(&mut s, "cell", 1);
    step(&mut s, "hide", 2);
    saved(&mut s, "add, cell, hide");
    // Not only in a new file: in the file itself again, after one more change.
    step(&mut s, "cell", 3);
    saved(&mut s, "one more change");
}

fn pairs(first: &str) {
    run(&[first]);
    for second in OPS {
        run(&[first, second]);
    }
}
