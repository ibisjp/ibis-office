// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0324 (design: tasks/doc/test-design/K0324.md, M01-M03): the memory the dependencies of a workbook's formulas take (`DependencyIndex`), for each formula, with every allocation of this program counted. The
//! workbook has the formulas of `test/benchmark/coffee-chain-sales-report.xlsx`: twelve sheets of 45,676, four of eight in ten SUMIFS over whole columns, the rest an IFERROR of a division. Before the parsed
//! trees were shared a formula took 1,039 bytes (measured, 2026-12-24).
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ibis_calc::CellValue;
use ibis_calc::eval::Book;
use ibis_calc::recalc::{CellId, DependencyIndex};

struct Counting;
static HELD: AtomicUsize = AtomicUsize::new(0);
static TURN: Mutex<()> = Mutex::new(());

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        HELD.fetch_add(layout.size(), Ordering::SeqCst);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        HELD.fetch_add(new_size, Ordering::SeqCst);
        HELD.fetch_sub(layout.size(), Ordering::SeqCst);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// Sheets of formulas: `formulas[sheet]` is `rows` rows of `columns`.
struct Filled {
    names: Vec<String>,
    rows: u32,
    columns: u32,
    formulas: Vec<Vec<String>>,
}

impl Book for Filled {
    fn sheet_count(&self) -> usize {
        self.names.len()
    }
    fn sheet_name(&self, sheet: usize) -> &str {
        &self.names[sheet]
    }
    fn value(&self, _sheet: usize, row: u32, _column: u32) -> CellValue {
        CellValue::Number(f64::from(row))
    }
    fn formula(&self, sheet: usize, row: u32, column: u32) -> Option<&str> {
        if row >= self.rows || column >= self.columns {
            return None;
        }
        self.formulas.get(sheet)?.get((row * self.columns + column) as usize).map(String::as_str)
    }
    fn for_each_cell(&self, _s: usize, _a: (u32, u32, u32, u32), _f: &mut dyn FnMut(u32, u32, &CellValue)) {}
    fn extent(&self, _sheet: usize) -> (u32, u32) {
        (self.rows, self.columns)
    }
    fn defined_name(&self, _name: &str, _sheet: Option<usize>) -> Option<String> {
        None
    }
    fn dynamic(&self, _sheet: usize, _row: u32, _column: u32) -> bool {
        false
    }
}

fn letters(column: u32) -> char {
    char::from(b'A' + column as u8)
}

fn filled(sheets: usize, rows: u32, columns: u32, formula: impl Fn(usize, u32, u32) -> String) -> Filled {
    let mut names: Vec<String> = (0..sheets).map(|n| format!("Sales_{n}")).collect();
    let formulas = (0..sheets).map(|s| (0..rows).flat_map(|r| (0..columns).map(move |c| (r, c))).map(|(r, c)| formula(s, r, c)).collect()).collect();
    names.push("Raw_Beverages".to_string());
    Filled { names, rows, columns, formulas }
}

/// The bytes the index of the book holds for each formula, and the index.
fn bytes_each(book: &Filled) -> (f64, DependencyIndex) {
    let cells: Vec<CellId> = (0..book.formulas.len()).flat_map(|s| (0..book.rows).flat_map(move |r| (0..book.columns).map(move |c| (s, r, c)))).collect();
    let before = HELD.load(Ordering::SeqCst);
    let index = DependencyIndex::build(book, &cells);
    let held = HELD.load(Ordering::SeqCst) - before;
    (held as f64 / cells.len() as f64, index)
}

/// The formulas of the coffee chain's report: two sheets of SUMIFS to one of IFERROR.
fn coffee(sheets: usize, rows: u32) -> Filled {
    filled(sheets, rows, 19, |s, r, c| {
        if s % 3 == 2 {
            format!("IFERROR(Sales_{}!{}{}/Sales_{}!{}{},0)", s - 2, letters(c + 1), r + 2, s - 1, letters(c + 1), r + 2)
        } else {
            let from = letters(2 + c / 2);
            format!("SUMIFS(Raw_Beverages!{from}:{from},Raw_Beverages!$A:$A,$A{},Raw_Beverages!$B:$B,\"{}\")", r + 2, if c % 2 == 0 { "Store" } else { "Online" })
        }
    })
}

/// M01: at most 500 bytes a formula (a dependency list of six areas takes 192 by itself).
#[test]
#[ignore = "K0324: 実装待ち"]
fn k0324_m01_a_formula_of_the_coffee_report_takes_at_most_500_bytes() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (each, _index) = bytes_each(&coffee(6, 2404));
    eprintln!("the coffee chain's report: {each:.0} bytes a formula");
    assert!(each <= 500.0, "{each:.0} bytes a formula, at most 500");
}

/// M02: what a formula adds does not grow with its length: a long formula filled down adds little more than a short one that refers to the same cells.
#[test]
#[ignore = "K0324: 実装待ち"]
fn k0324_m02_a_long_formula_filled_down_takes_as_much_as_a_short_one() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (short, _a) = bytes_each(&filled(1, 20_000, 5, |_, r, c| format!("H{}+{c}", r + 5)));
    let long_text = |r: u32, c: u32| format!("IF(H{0}>{c},ROUND(H{0}*3+17,2)&\" of the \"&TEXT(2026,\"0000\")&IF({c}>3,\" and more of the same\",\"\"),1+2+3+4+5+6+7+8+9)", r + 5);
    let (long, _b) = bytes_each(&filled(1, 20_000, 5, |_, r, c| long_text(r, c)));
    eprintln!("short {short:.0}, long {long:.0} bytes a formula");
    // The same cell twice is one more area of 32 bytes in a list that doubles; the text and the tree are there once.
    assert!(long <= short + 150.0, "long {long:.0} bytes a formula, short {short:.0}");
}

/// M03: formulas that are all different (none can share) take no more than they did (1,015 bytes for this one before the trees were shared, and a tenth).
#[test]
fn k0324_m03_formulas_that_share_nothing_take_no_more_than_before() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (each, _index) = bytes_each(&filled(1, 20_000, 5, |_, r, c| format!("A{}*{}+B{}", (r * 7919) % 20_000 + 1, r * 5 + c, (r * 104_729) % 20_000 + 1)));
    eprintln!("nothing shared: {each:.0} bytes a formula");
    assert!(each <= MOST_UNSHARED, "{each:.0} bytes a formula, at most {MOST_UNSHARED}");
}

const MOST_UNSHARED: f64 = 1117.0;
