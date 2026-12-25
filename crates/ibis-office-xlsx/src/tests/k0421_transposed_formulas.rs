// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0421 (design: tasks/doc/test-design/K0421.md): formulas copied and pasted with 行列を入れ替える are the ones Excel writes, and give its values. The answers are Excel's
//! (`test/fixtures/k0421/excel.tsv`, measured in `test/fixtures/k0421/book.xlsx`: every cell of A1:Z40 of the sheets Main, S and T is its row x 100 + its column).
use super::SheetSteps;
use crate::clipboard::{PasteOp, PasteSpecialOptions, PasteType};
use crate::ext::*;
use crate::shell::scenario::{Scenario, repo_root};
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, SheetCommand, sheet_calc::sheet_of_slide};

pub(super) fn all() -> Vec<(&'static str, fn())> {
    vec![
        ("xlsx::k0421_t01_every_way_of_dollars_and_place", || formulas(&["layout "], true)),
        ("xlsx::k0421_t02_single_cells_and_other_sheets", || formulas(&["cell ", "to another sheet"], false)),
        ("xlsx::k0421_t03_ranges_and_the_edges_of_the_sheet", || formulas(&["area "], false)),
        ("xlsx::k0421_t04_ranges_that_touch_the_copied_cells", || formulas(&["overlap", "corners", "next to"], false)),
        ("xlsx::k0421_t05_whole_columns_and_rows", || formulas(&["whole", "block at"], false)),
        ("xlsx::k0421_t06_names_functions_and_more_sheets", || formulas(&["other", "more"], false)),
        ("xlsx::k0421_t07_table_references", || formulas(&["table "], false)),
        ("xlsx::k0421_t08_each_kind_of_paste", || formulas(&["paste kinds"], true)),
        ("xlsx::k0421_t09_array_formulas", || formulas(&["array one cell"], true)),
        ("xlsx::k0421_t10_every_way_in_pastes_the_same", every_way_in),
        ("xlsx::k0421_t11_undone_done_again_and_opened_again", undone_done_again_and_opened_again),
        ("xlsx::k0421_t12_over_the_copied_cells_is_refused", over_the_copied_cells),
        ("xlsx::k0421_t13_only_the_pasted_cells_change", only_the_pasted_cells_change),
    ]
}

/// One paste: the kind of case, the formula typed, the copied cells and the first one pasted in (each `Sheet!A1`), the kind of paste, and for each cell its formula, where it goes, and Excel's formula
/// and shown value there.
struct Paste {
    kind: String,
    typed: String,
    source: String,
    to: String,
    paste: String,
    cells: Vec<[String; 5]>,
}

fn measured(kinds: &[&str]) -> Vec<Paste> {
    let table = std::fs::read_to_string(repo_root().join("test/fixtures/k0421/excel.tsv")).unwrap();
    let mut out: Vec<Paste> = Vec::new();
    for line in table.lines().skip(1) {
        let c: Vec<&str> = line.split('\t').collect();
        // (`$XFD:$XFD` copied from row 1 is the last row in Excel, two cells: no document has it, and no rule of its own is made for it.)
        if !kinds.iter().any(|k| c[0].starts_with(k)) || (c[0] == "block at the top" && c[1] == "=SUM($XFD:$XFD)") {
            continue;
        }
        let same = out.last().is_some_and(|p| [&p.kind, &p.typed, &p.source, &p.to, &p.paste].into_iter().zip(&c).all(|(a, b)| a == b) && p.cells[0][0] != c[5]);
        if !same {
            out.push(Paste { kind: c[0].into(), typed: c[1].into(), source: c[2].into(), to: c[3].into(), paste: c[4].into(), cells: Vec::new() });
        }
        out.last_mut().unwrap().cells.push([5, 6, 7, 8, 9].map(|i| c[i].to_string()));
    }
    assert!(!out.is_empty());
    out
}

/// `Main!F5:H6`: the number of the sheet from 1, and the cells.
fn place(text: &str) -> (usize, CellRange) {
    let (sheet, cells) = text.split_once('!').unwrap();
    let (a, b) = cells.split_once(':').unwrap_or((cells, cells));
    let ((c0, r0), (c1, r1)) = (super::parse(a), super::parse(b));
    (["Main", "S", "T"].iter().position(|s| *s == sheet).unwrap() + 1, CellRange { first_row: r0, first_column: c0, last_row: r1, last_column: c1 })
}

fn put(s: &mut Scenario, cells: Vec<(String, CellInput)>) {
    let edits = cells
        .into_iter()
        .map(|(at, input)| {
            let (column, row) = super::parse(&at);
            CellEdit { row, column, input }
        })
        .collect();
    s.update_without_settle(|e, _, _| {
        let sheet = e.current_slide;
        e.document.execute(vec![Command::Sheet(SheetCommand::SetCells { sheet, edits })]).unwrap();
    });
}

fn open() -> Scenario {
    crate::native_shape_clipboard::simulate_html(None);
    crate::native_shape_clipboard::simulate_embed_source(None);
    Scenario::open(repo_root().join("test/fixtures/k0421/book.xlsx").to_str().unwrap())
}

fn copy(s: &mut Scenario, p: &Paste) {
    let (sheet, range) = place(&p.source);
    s.page(sheet);
    put(s, p.cells.iter().map(|c| (c[0].clone(), CellInput::Formula(c[1].trim_start_matches(['=', '{']).split('}').next().unwrap().to_string()))).collect());
    s.update(|e, _, cx| {
        e.set_selected_ranges(&[range]);
        e.copy_cells(false, cx);
    });
    let (sheet, first) = place(&p.to);
    s.page(sheet);
    s.update(|e, _, _| e.set_selected_ranges(&[first]));
}

fn options(paste: &str) -> PasteSpecialOptions {
    let paste_type = match paste {
        "all" | "all with the theme" => PasteType::All,
        "formulas" => PasteType::Formulas,
        "formulas and number formats" => PasteType::FormulasAndNumberFormats,
        "all but borders" => PasteType::AllExceptBorders,
        "values" => PasteType::Values,
        "values and number formats" => PasteType::ValuesAndNumberFormats,
        other => panic!("{other}"),
    };
    PasteSpecialOptions { paste_type, operation: PasteOp::None, skip_blanks: false, transpose: true }
}

/// What a cell holds as Excel's `Formula2` gives it: the formula, or the value.
fn held(s: &mut Scenario, cell: &str) -> String {
    match s.formula(cell) {
        Some(f) => format!("={f}"),
        None => s.shown(cell),
    }
}

/// Copies and pastes each case of `kinds` and compares the formulas (and what is shown, `shown`).
fn formulas(kinds: &[&str], shown: bool) {
    let mut s = open();
    let (mut wrong, mut n) = (Vec::new(), 0);
    let pastes = measured(kinds);
    for p in &pastes {
        copy(&mut s, p);
        s.update(|e, _, cx| {
            e.apply_paste_special_options(options(&p.paste), cx);
            // On another sheet a name of the workbook is asked about (はい: the one there is, #100); Excel's COM, which the table is from, does not ask.
            if e.sheet_state().is_some_and(|s| s.panels.paste_names.is_some()) {
                e.paste_names_yes_to_all(cx);
            }
        });
        for [_, formula, to, excel, value] in &p.cells {
            n += 1;
            let ours = held(&mut s, to);
            let excel = excel.trim_start_matches('{').split('}').next().unwrap();
            let there = s.shown(to);
            // (A value alone is compared as it is shown: `#VALUE!` and the numbers are the same in every language.)
            if ours != excel || (shown && there != *value && !sees_itself(excel, to)) {
                wrong.push(format!("{} {} -> {} {to} ({}): {formula} became {ours} {there}, Excel {excel} {value}", p.kind, p.source, p.to, p.paste));
            }
        }
        // The two places as they were, for the next.
        put(&mut s, p.cells.iter().map(|c| (c[2].clone(), as_made(&c[2]))).collect());
        s.page(place(&p.source).0);
        put(&mut s, p.cells.iter().map(|c| (c[0].clone(), as_made(&c[0]))).collect());
    }
    assert!(wrong.is_empty(), "{} of {n} cells ({} pastes) differ from Excel's:\n{}", wrong.len(), pastes.len(), wrong.join("\n"));
}

/// Whether the formula, pasted in `cell` of the same sheet, sums its own cell. (Excel's value of such a circle is what the pasting's one calculation left there, not its answer: 13 cells.)
fn sees_itself(formula: &str, cell: &str) -> bool {
    let (column, row) = super::parse(cell);
    let mut found = false;
    ibis_calc::formula::rewrite_references(formula.trim_start_matches('='), |r| {
        found |= r.sheet.is_none() && (r.start.row..=r.end.row).contains(&row) && (r.start.column..=r.end.column).contains(&column);
        Some(r.clone())
    });
    found
}

/// What the workbook has in a cell: row x 100 + column in A1:Z40, else nothing.
fn as_made(cell: &str) -> CellInput {
    let (column, row) = super::parse(cell);
    if row < 40 && column < 26 { CellInput::Value(CellValue::Number(f64::from((row + 1) * 100 + column + 1))) } else { CellInput::Clear }
}

/// The three formulas each way in is tried with: a running total, one with `$` on the column alone, and one that points at the copied cells.
fn few() -> Vec<Paste> {
    let pastes: Vec<Paste> = measured(&["area block", "cell before", "cell inside"]).into_iter().filter(|p| p.to == "Main!K20" && ["=SUM($B$2:D4)", "=$B2", "=$G$5"].contains(&p.typed.as_str())).collect();
    assert_eq!(pastes.len(), 3);
    pastes
}

fn expect(s: &mut Scenario, p: &Paste, what: &str) {
    for [_, formula, to, excel, _] in &p.cells {
        assert_eq!(held(s, to), *excel, "{what}: {formula} in {to}");
    }
}

/// T10: the menu, the dialog with 行列を入れ替える on, and the button that a paste leaves (貼り付けのオプション) give the same formulas.
fn every_way_in() {
    let mut s = open();
    for p in few() {
        for way in ["menu", "dialog", "paste button"] {
            copy(&mut s, &p);
            match way {
                "menu" => s.menu("xlsx.paste-transpose"),
                "dialog" => {
                    s.key("cmd-alt-v");
                    s.update(|e, window, cx| {
                        e.sheet_state_mut().and_then(|s| s.panels.paste_special_dialog.as_mut()).expect("the dialog").transpose = true;
                        e.apply_paste_special_dialog(window, cx);
                    });
                }
                _ => {
                    s.key("cmd-v");
                    s.update(|e, _, cx| e.repaste_as(crate::clipboard::PasteSpecial::Transpose, cx));
                }
            }
            expect(&mut s, &p, way);
            put(&mut s, p.cells.iter().map(|c| (c[2].clone(), as_made(&c[2]))).collect());
        }
    }
}

/// T11: undone the cells are as they were, done again they have Excel's formulas, and so does the file.
fn undone_done_again_and_opened_again() {
    for (i, p) in few().iter().enumerate() {
        let mut s = open();
        copy(&mut s, p);
        let before: Vec<String> = p.cells.iter().map(|c| held(&mut s, &c[2])).collect();
        s.menu("xlsx.paste-transpose");
        s.key("cmd-z");
        assert_eq!(p.cells.iter().map(|c| held(&mut s, &c[2])).collect::<Vec<_>>(), before, "undone");
        s.key("cmd-shift-z");
        expect(&mut s, p, "done again");
        let path = s.save_as(&format!("k0421-{i}.xlsx"));
        drop(s);
        let mut s = Scenario::open(path.to_str().unwrap());
        expect(&mut s, p, "opened again");
    }
}

/// T12: where the pasted cells would lie over the copied ones and are not of the same shape, Excel refuses (「この選択は適切ではありません」): nothing changes and the reason is told.
fn over_the_copied_cells() {
    for p in measured(&["over the copied cells"]) {
        let mut s = open();
        let (sheet, range) = place(&p.source);
        s.page(sheet);
        let (column, row) = (range.first_column, range.first_row);
        s.update(|e, _, cx| {
            e.set_selected_ranges(&[range]);
            e.copy_cells(false, cx);
            e.set_selected_ranges(&[place(&p.to).1]);
        });
        let all = |s: &mut Scenario| -> Vec<String> {
            (row..row + 6).flat_map(|r| (column..column + 6).map(move |c| (r, c))).map(|(r, c)| held(s, &ibis_doc_model::cell_name(c, r))).collect()
        };
        let (before, status) = (all(&mut s), s.status_texts());
        s.menu("xlsx.paste-transpose");
        assert_eq!(all(&mut s), before, "{} to {}", p.source, p.to);
        assert_ne!(s.status_texts(), status, "the reason is told");
    }
}

/// T13: the copied cells, the cells round the pasted ones and the other sheets stay as they were.
fn only_the_pasted_cells_change() {
    let everything = |s: &mut Scenario| -> Vec<String> {
        (1..=3)
            .flat_map(|page| {
                s.page(page);
                s.with(|e, _| {
                    let sheet = sheet_of_slide(e.slide()).unwrap();
                    (0..45).flat_map(|r| (0..30).map(move |c| (r, c))).map(|(r, c)| sheet.cell(r, c).map(|cell| format!("{:?} {}", cell.formula, cell.text)).unwrap_or_default()).collect::<Vec<_>>()
                })
            })
            .collect()
    };
    for p in few() {
        let mut s = open();
        copy(&mut s, &p);
        let before = everything(&mut s);
        s.page(1);
        s.menu("xlsx.paste-transpose");
        let after = everything(&mut s);
        let pasted: Vec<usize> = p.cells.iter().map(|c| { let (column, row) = super::parse(&c[2]); (row * 30 + column) as usize }).collect();
        let changed: Vec<usize> = (0..before.len()).filter(|&i| before[i] != after[i] && !pasted.contains(&i)).collect();
        assert!(changed.is_empty(), "{}: {} other cells changed, the first {:?} to {:?}", p.typed, changed.len(), before[changed[0]], after[changed[0]]);
    }
}
