// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0197 (tasks/doc/test-design/K0197-csv-number-buttons.md; the numbers are that document's): a CSV is read as text as before, and a number format's button (%, 桁区切り, 通貨,
//! 小数点以下の桁) makes numbers of the numbers held as text before it formats them (the user's answer B). The result is what the same button does on the same numbers held as numbers.

use super::SheetSteps;
use crate::ext::*;
use crate::shell::scenario::Scenario;
use crate::shell::scenario::button_probe as buttons;
use ibis_doc_model::error_check::{ErrorKind, errors_at};
use ibis_doc_model::sheet_calc::sheet_of_slide;
use ibis_doc_model::{CellEdit, CellInput, CellRange, CellValue, Command, SheetCommand, StyleChange};

/// The CSV of the design (4.): 品名, 金額 (2000, "1,500", -300), 小数, コード (007...), カード (16 digits).
const CSV: &str = "品名,金額,小数,コード,カード\nりんご,2000,1234.5,007,1234567890123456\nみかん,\"1,500\",0.25,0123,4111111111111111\nぶどう,-300,1E5,12E3,\n"; // i18n-ok (test data)

fn csv_file(name: &str, text: &str) -> String {
    let dir = crate::shell::scenario::repo_root().join("target/scenario-input");
    std::fs::create_dir_all(&dir).unwrap();
    crate::shell::scenario::write_input(dir.join(name), text).unwrap();
    format!("target/scenario-input/{name}")
}

/// The CSV opened with the numbers read as text (the setting 「Excel と同じに読む」 off), or (`excel`) as numbers.
fn book_with(excel: bool) -> Scenario {
    let path = csv_file("k0197.csv", CSV);
    let mut s = ibis_calc::input::with_csv_excel_compat(excel, || Scenario::open(&path));
    s.size(1280., 800.);
    s.settle();
    s
}

fn book() -> Scenario {
    let mut s = book_with(false);
    assert_eq!(s_value(&mut s, "B2"), CellValue::Text("2000".into()), "R1: the CSV's numbers are text");
    s
}

fn s_value(s: &mut Scenario, reference: &str) -> CellValue {
    let (column, row) = super::parse(reference);
    s.with(|e, _| sheet_of_slide(e.slide()).and_then(|sh| sh.cell(row, column)).map(|c| c.value.clone()).unwrap_or_default())
}

fn format_of(s: &mut Scenario, reference: &str) -> String {
    let (column, row) = super::parse(reference);
    s.with(|e, _| {
        let sheet = sheet_of_slide(e.slide()).unwrap();
        let style = sheet.cell(row, column).map_or(0, |c| c.style as usize);
        sheet.styles.get(style).map(|st| st.number_format.clone()).unwrap_or_default()
    })
}

fn flagged(s: &mut Scenario, reference: &str) -> bool {
    let (column, row) = super::parse(reference);
    s.with(|e, _| errors_at(sheet_of_slide(e.slide()).unwrap(), row, column).contains(&ErrorKind::NumberAsText))
}

fn select(s: &mut Scenario, reference: &str) {
    let reference = reference.to_string();
    s.update(move |e, window, cx| {
        e.go_to_reference(&reference, window, cx);
    });
    s.settle();
}

/// Put values (`Text` or `Number`) and formulas in cells, as one edit (not by typing: typing reads them).
fn put(s: &mut Scenario, cells: &[(&str, CellInput)]) {
    let edits: Vec<CellEdit> = cells
        .iter()
        .map(|(r, input)| {
            let (column, row) = super::parse(r);
            CellEdit { row, column, input: input.clone() }
        })
        .collect();
    s.update(move |e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetCells { sheet: slide, edits })], cx);
    });
    s.settle();
}

fn text(t: &str) -> CellInput {
    CellInput::Value(CellValue::Text(t.into()))
}

fn number(n: f64) -> CellInput {
    CellInput::Value(CellValue::Number(n))
}

#[derive(Clone)]
enum Press {
    Button(&'static str),
    Menu(&'static str),
    Format(String),
}

fn press(s: &mut Scenario, how: &Press) {
    match how {
        Press::Button(id) => {
            let _probe = buttons::Probe::new();
            s.update(|_, _, cx| cx.notify());
            s.settle();
            // The toolbar's buttons are probed as `{id}-{index}` (`comma-5`).
            let key = buttons::all().into_iter().find(|k| k.strip_prefix(&format!("{id}-")).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))).unwrap_or_else(|| panic!("button {id}: {:?}", buttons::all()));
            buttons::click(s, &key);
        }
        // An item that is in no menu of the menu bar now (`menus.connect` finds none) is not pressed: `in_menus` leaves it out.
        Press::Menu(id) => s.menu(id),
        Press::Format(code) => {
            let code = code.clone();
            s.update(move |e, _, cx| e.format_cells(StyleChange::NumberFormat(code), cx));
        }
    }
    s.settle();
}

/// The amounts as numbers in G2:G4 (the sample of R3: what the button does on numbers).
fn with_sample(s: &mut Scenario) {
    put(s, &[("G2", number(2000.0)), ("G3", number(1500.0)), ("G4", number(-300.0))]);
}

/// R3: B2:B4 (made numbers) and the sample G2:G4 alike: the value, the format and the text shown.
fn like_the_sample(s: &mut Scenario, what: &str) {
    for row in 2..=4 {
        let (b, g) = (format!("B{row}"), format!("G{row}"));
        assert!(matches!(s_value(s, &b), CellValue::Number(_)), "{what}: {b} is a number: {:?}", s_value(s, &b));
        assert_eq!(s_value(s, &b), s_value(s, &g), "{what}: {b}'s value");
        assert_eq!(format_of(s, &b), format_of(s, &g), "{what}: {b}'s format");
        assert_eq!(s.clone_shown(&b), s.clone_shown(&g), "{what}: {b}'s text");
        assert!(!flagged(s, &b), "{what}: B9 {b} has no green triangle");
    }
}

trait Shown {
    fn clone_shown(&mut self, reference: &str) -> String;
}
impl Shown for Scenario {
    fn clone_shown(&mut self, reference: &str) -> String {
        let (column, row) = super::parse(reference);
        self.with(|e, _| sheet_of_slide(e.slide()).and_then(|sh| sh.cell(row, column)).map(|c| c.text.clone()).unwrap_or_default())
    }
}

/// Whether the menu item `id` is in a menu of the menu bar (E2 names some ids that `menus.connect` wires but no menu lists).
fn in_menus(s: &mut Scenario, how: &Press) -> bool {
    match how {
        Press::Menu(id) => {
            let there = s.menu_state(id).is_some();
            eprintln!("K0197 E2: {id} {}", if there { "is in the menus" } else { "is in no menu" });
            there
        }
        _ => true,
    }
}

/// The buttons and the menu items, each on B2:B4 and on the sample.
fn presses() -> Vec<(&'static str, Press)> {
    vec![
        ("B1 E1 %", Press::Button("percent")),
        ("B2 E1 桁区切り", Press::Button("comma")),
        ("B3 E1 通貨", Press::Button("currency")),
        ("B5 E1 小数点以下の桁を増やす", Press::Button("decimal-more")),
        ("B6 E1 小数点以下の桁を減らす", Press::Button("decimal-less")),
        ("E2 xlsx.percent-style", Press::Menu("xlsx.percent-style")),
        ("E2 xlsx.comma-style", Press::Menu("xlsx.comma-style")),
        ("E2 _shell.comma-style", Press::Menu("_shell.comma-style")),
        ("E2 xlsx.increase-decimal", Press::Menu("xlsx.increase-decimal")),
        ("E2 xlsx.decrease-decimal", Press::Menu("xlsx.decrease-decimal")),
    ]
}

/// B1 B2 B3 B5 B6 B9 E1 E2 R3: each button and menu item makes the amounts numbers with the format the same press gives numbers.
pub fn b_each_button_converts_like_numbers() {
    for (what, how) in presses() {
        let mut s = book();
        if !in_menus(&mut s, &how) {
            continue;
        }
        with_sample(&mut s);
        select(&mut s, "B2:B4");
        press(&mut s, &how);
        select(&mut s, "G2:G4");
        press(&mut s, &how);
        like_the_sample(&mut s, what);
        assert_eq!(s_value(&mut s, "B1"), CellValue::Text("金額".into()), "{what}: R6 the heading stays"); // i18n-ok (test data)
    }
}

/// B4: the six items of the ¥ button's list.
pub fn b4_every_currency_item_converts() {
    for (symbol, decimals) in [("¥", 0), ("$", 2), ("£", 2), ("€", 2), ("¥", 2), ("CHF", 2)] {
        let code = crate::toolbar::currency_code(symbol, decimals);
        let mut s = book();
        with_sample(&mut s);
        select(&mut s, "B2:B4");
        press(&mut s, &Press::Format(code.clone()));
        select(&mut s, "G2:G4");
        press(&mut s, &Press::Format(code.clone()));
        like_the_sample(&mut s, &format!("B4 {symbol} {decimals}"));
        assert_eq!(format_of(&mut s, "B2"), code);
    }
}

/// B7 B8: a cell of 標準 alignment shows the number right (its alignment stays General; a number of General is drawn right); one set to the left stays left.
pub fn b7_b8_alignment() {
    let mut s = book();
    select(&mut s, "B3");
    s.update(|e, _, cx| e.format_cells(StyleChange::HorizontalAlignment(ibis_doc_model::CellAlign::Left), cx));
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    let align = |s: &mut Scenario, r: &str| {
        let (column, row) = super::parse(r);
        s.with(|e, _| {
            let sheet = sheet_of_slide(e.slide()).unwrap();
            sheet.styles[sheet.cell(row, column).unwrap().style as usize].align
        })
    };
    assert_eq!(align(&mut s, "B2"), ibis_doc_model::CellAlign::General, "B7: 標準 stays (a number is drawn right)");
    assert!(matches!(s_value(&mut s, "B2"), CellValue::Number(_)));
    assert_eq!(align(&mut s, "B3"), ibis_doc_model::CellAlign::Left, "B8: the left alignment stays");
    assert_eq!(s_value(&mut s, "B3"), CellValue::Number(1500.0));
}

/// B10 (D4 A): cells of the text format (@) become numbers too, with the button's format.
pub fn b10_text_format_cells_convert() {
    let mut s = book();
    select(&mut s, "C2:C3");
    press(&mut s, &Press::Format("@".into()));
    assert_eq!(s_value(&mut s, "C2"), CellValue::Text("1234.5".into()), "@ alone changes no value");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "C2"), CellValue::Number(1234.5));
    assert_eq!(s_value(&mut s, "C3"), CellValue::Number(0.25));
    assert_eq!(format_of(&mut s, "C2"), "#,##0");
}

/// B11: with the setting that reads a CSV as Excel does, the amounts are numbers already and the buttons do what they did.
pub fn b11_excel_typing_unchanged() {
    let mut s = book_with(true);
    assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0));
    with_sample(&mut s);
    for (what, how) in presses() {
        if !in_menus(&mut s, &how) {
            continue;
        }
        select(&mut s, "B2:B4");
        press(&mut s, &how);
        select(&mut s, "G2:G4");
        press(&mut s, &how);
        like_the_sample(&mut s, what);
    }
}

/// The texts of the design's table (3., T1 to T19), one a row in column J from J1.
fn rule_texts() -> Vec<String> {
    let mut texts: Vec<String> = [
        "2000", "1234.5", "0", "0.5", ".5", "5.", " 2000 ", "-2000", "+2000", "(2000)", "2000-", "007", "0123", "-007", "1234567890123456", "123456789012345", "1E5", "1.2e-3", "12E3", "2,000", "1,234,567.5", "20,00", "1,2,3", "２０００", "－５", "１，０００", "٢٠٠٠", "२०००",
        "¥2,000", "$5", "￥2000", "50%", "2026/12/9", "12:30", "12/31", "TRUE", "#N/A", "2000円", "1 234", "1.234,5", "   ",
    ]
    .iter()
    .map(|t| t.to_string())
    .collect();
    texts.push("1".repeat(32767));
    texts
}

/// T-2 T-3 E9: the rule table on the sheet with 桁区切り: each text becomes what `button_number` says (the same function), or keeps its text and takes the format only.
/// T-4: a formula, a logical value and an error in the selection stay.
pub fn t_the_button_follows_the_rule_table() {
    let mut s = book();
    let texts = rule_texts();
    let refs: Vec<String> = (1..=texts.len()).map(|i| format!("J{i}")).collect();
    let mut cells: Vec<(&str, CellInput)> = refs.iter().zip(&texts).map(|(r, t)| (r.as_str(), text(t))).collect();
    let after = texts.len();
    let (f, b, er) = (format!("J{}", after + 1), format!("J{}", after + 2), format!("J{}", after + 3));
    cells.push((f.as_str(), CellInput::Formula("B2*2".into())));
    cells.push((b.as_str(), CellInput::Value(CellValue::Bool(true))));
    cells.push((er.as_str(), CellInput::Value(CellValue::Error(ibis_calc::value::CellError::NA))));
    put(&mut s, &cells);
    select(&mut s, &format!("J1:J{}", after + 4));
    press(&mut s, &Press::Button("comma"));
    for (r, t) in refs.iter().zip(&texts) {
        let want = ibis_doc_model::number_text::button_number(t).map(CellValue::Number).unwrap_or_else(|| CellValue::Text(t.clone()));
        assert_eq!(s_value(&mut s, r), want, "T-2 {r} {:?}", &t[..t.len().min(20)]);
        assert_eq!(format_of(&mut s, r), "#,##0", "T-3 {r}: the format is put either way");
    }
    assert_eq!(s_value(&mut s, &b), CellValue::Bool(true), "T-4 a logical value stays");
    assert!(matches!(s_value(&mut s, &er), CellValue::Error(_)), "T-4 an error stays");
    assert_eq!(s.formula(&f).as_deref(), Some("B2*2"), "T-4 the formula stays");
}

/// T-5: a merged cell: its top left is looked at.
pub fn t5_merged_cell_converts() {
    let mut s = book();
    put(&mut s, &[("K2", text("2000"))]);
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Merge { sheet: slide, range: CellRange { first_row: 1, last_row: 1, first_column: 10, last_column: 11 }, center: false })], cx);
    });
    select(&mut s, "K2");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "K2"), CellValue::Number(2000.0));
}

/// S1 S2 S3: one cell, a range, two ranges.
pub fn s1_s2_s3_selections() {
    let mut s = book();
    select(&mut s, "B2");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "S1");
    assert_eq!(s_value(&mut s, "B3"), CellValue::Text("1,500".into()), "S1: only the selected cell");
    drop(s);
    let mut s = book();
    select(&mut s, "B2:C4");
    press(&mut s, &Press::Button("comma"));
    assert_eq!((s_value(&mut s, "B4"), s_value(&mut s, "C3")), (CellValue::Number(-300.0), CellValue::Number(0.25)), "S2");
    assert_eq!(s_value(&mut s, "C4"), CellValue::Text("1E5".into()), "S2: an exponent stays text (T9)");
    drop(s);
    let mut s = book();
    // B2:B3, then C3 added with Ctrl (⌘) and a click (Excel's Ctrl+クリック).
    select(&mut s, "B2:B3");
    let c3 = s.with(|e, _| e.cell_center(2, 2)).unwrap();
    s.dispatch_click_with((f32::from(c3.x), f32::from(c3.y)), gpui_kit::Modifiers { platform: true, ..Default::default() });
    s.settle();
    assert_eq!(s.with(|e, _| e.selected_ranges().len()), 2, "two ranges selected");
    press(&mut s, &Press::Button("comma"));
    assert_eq!((s_value(&mut s, "B3"), s_value(&mut s, "C3")), (CellValue::Number(1500.0), CellValue::Number(0.25)), "S3: both ranges");
    assert_eq!(s_value(&mut s, "C2"), CellValue::Text("1234.5".into()), "S3: not selected");
}

/// S4 S5: the whole column (its header clicked: K0197's own way), the whole row, the whole sheet (Ctrl+A).
pub fn s4_s5_whole_column_row_and_sheet() {
    let mut s = book();
    let b = s.header("B");
    s.click(b);
    s.settle();
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "B1"), CellValue::Text("金額".into()), "S4: the heading stays"); // i18n-ok (test data)
    for (r, n) in [("B2", 2000.0), ("B3", 1500.0), ("B4", -300.0)] {
        assert_eq!(s_value(&mut s, r), CellValue::Number(n), "S4 {r}");
    }
    drop(s);
    let mut s = book();
    let row = s.header("2");
    s.click(row);
    s.settle();
    press(&mut s, &Press::Button("comma"));
    assert_eq!((s_value(&mut s, "B2"), s_value(&mut s, "C2")), (CellValue::Number(2000.0), CellValue::Number(1234.5)), "S5 the row");
    assert_eq!((s_value(&mut s, "D2"), s_value(&mut s, "E2")), (CellValue::Text("007".into()), CellValue::Text("1234567890123456".into())), "S5 the row: T7 T8 stay");
    drop(s);
    let mut s = book();
    s.click_cell("A1");
    let corner = s.header_corner();
    s.click(corner);
    s.settle();
    press(&mut s, &Press::Button("comma"));
    assert_eq!((s_value(&mut s, "B3"), s_value(&mut s, "C4")), (CellValue::Number(1500.0), CellValue::Text("1E5".into())), "S5 the sheet");
}

/// S6: a hidden row takes the value as it takes the format (the cells changed are the cells formatted).
pub fn s6_hidden_rows_same_as_format() {
    let mut s = book();
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetHidden { sheet: slide, axis: ibis_calc::formula::Axis::Rows, first: 2, last: 2, hidden: true })], cx);
    });
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(format_of(&mut s, "B3"), "#,##0", "the hidden row is formatted");
    assert_eq!(s_value(&mut s, "B3"), CellValue::Number(1500.0), "S6: and its value made a number");
}

/// S7: 100,000 lines (a heading and 99,999 numbers: the first part a CSV is opened with, `read_file`'s 100,000 rows) of a column, selected by its header: quick, and one Undo takes it back.
pub fn s7_large_column_is_quick() {
    let rows = 99_999usize;
    let mut csv = String::from("金額\n"); // i18n-ok (test data)
    for i in 0..rows {
        csv.push_str(&format!("{}\n", 1000 + i % 9000));
    }
    let path = csv_file("k0197-large.csv", &csv);
    let mut s = ibis_calc::input::with_csv_excel_compat(false, || Scenario::open(&path));
    s.size(1280., 800.);
    s.settle();
    let a = s.header("A");
    s.click(a);
    s.settle();
    let start = crate::clock::Instant::now();
    s.update(|e, _, cx| e.format_cells(StyleChange::NumberFormat("#,##0".into()), cx));
    let took = start.elapsed();
    eprintln!("K0197 S7: {rows} rows made numbers and formatted in {took:?}");
    assert!(took.as_secs_f64() < 2.0, "S7 (D6: 2 s): {took:?}");
    assert_eq!(s_value(&mut s, &format!("A{}", rows + 1)), CellValue::Number((1000 + (rows - 1) % 9000) as f64));
    s.key("cmd-z");
    s.settle();
    assert_eq!(s_value(&mut s, "A2"), CellValue::Text("1000".into()), "S7: one Undo");
}

/// S8 (D5 A): a protected sheet that allows formatting but whose cells are locked: neither the values nor the formats change, and the protection's message is shown.
pub fn s8_protected_sheet() {
    let mut s = book();
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        let protection = ibis_doc_model::SheetProtection { allowed: ibis_doc_model::ProtectionAllowed { format_cells: true, ..Default::default() }, ..Default::default() };
        e.run_sheet(vec![Command::Sheet(SheetCommand::SetProtection { sheet: slide, protection: Some(protection) })], cx);
    });
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Format("#,##0".into()));
    assert_eq!(s_value(&mut s, "B2"), CellValue::Text("2000".into()), "S8: the value stays");
    assert_ne!(format_of(&mut s, "B2"), "#,##0", "S8: the format is not put either");
    assert!(s.with(|e, _| e.status.is_some() || e.dialog_is_modal()), "S8: the protection's message");
}

/// U1 U2 U3 U4: one Undo takes back the values and the format; Redo makes them again; each press is its own step; the workbook is changed.
pub fn u_undo_and_redo() {
    for (what, how) in presses() {
        let mut s = book();
        if !in_menus(&mut s, &how) {
            continue;
        }
        let before = format_of(&mut s, "B2");
        select(&mut s, "B2:B4");
        press(&mut s, &how);
        assert!(s.with(|e, _| e.is_dirty()), "U4 {what}");
        s.key("cmd-z");
        s.settle();
        assert_eq!(s_value(&mut s, "B2"), CellValue::Text("2000".into()), "U1 {what}");
        assert_eq!(format_of(&mut s, "B2"), before, "U1 {what}: the format");
        assert!(flagged(&mut s, "B2"), "U1 {what}: the green triangle is back");
        s.key("cmd-shift-z");
        s.settle();
        assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "U2 {what}");
    }
    let mut s = book();
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("percent"));
    press(&mut s, &Press::Button("comma"));
    s.key("cmd-z");
    s.settle();
    assert_eq!((s_value(&mut s, "B2"), format_of(&mut s, "B2")), (CellValue::Number(2000.0), "0%".to_string()), "U3 one step back: %");
    s.key("cmd-z");
    s.settle();
    assert_eq!(s_value(&mut s, "B2"), CellValue::Text("2000".into()), "U3 two steps back: text");
}

/// C1 C2: SUM, COUNT and a comparison are calculated again.
pub fn c_formulas_recalculate() {
    let mut s = book();
    put(&mut s, &[("F2", CellInput::Formula("SUM(B2:B4)".into())), ("F3", CellInput::Formula("COUNT(B2:B4)".into())), ("F4", CellInput::Formula("ISNUMBER(B2)".into()))]);
    assert_eq!((s_value(&mut s, "F2"), s_value(&mut s, "F3")), (CellValue::Number(0.0), CellValue::Number(0.0)), "before: text is not counted");
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "F2"), CellValue::Number(3200.0), "C1");
    assert_eq!(s_value(&mut s, "F3"), CellValue::Number(3.0), "C2 COUNT");
    assert_eq!(s_value(&mut s, "F4"), CellValue::Bool(true), "C2");
}

/// F1 F2: saved as xlsx, the amounts are numbers (`<v>`, no shared string) with the format; opened again, the same.
pub fn f1_f2_xlsx_saves_numbers() {
    let mut s = book();
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    let path = s.save_as("k0197.xlsx");
    let xml = ibis_formats::test_files::part_text(&std::fs::read(&path).unwrap(), "xl/worksheets/sheet1.xml").unwrap();
    let b2 = xml.split("<c r=\"B2\"").nth(1).and_then(|r| r.split("</c>").next()).unwrap_or_default().to_string();
    assert!(b2.contains("<v>2000</v>") && !b2.contains("t=\"s\"") && !b2.contains("inlineStr"), "F1: {b2}");
    drop(s);
    let mut s = Scenario::open(&path.to_string_lossy());
    assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "F2");
    assert_eq!(format_of(&mut s, "B2"), "#,##0", "F2");
    assert_eq!(s.clone_shown("B2"), "2,000");
}

/// F4 F5: saved as CSV, the text shown ("2,000"); that CSV opened as text again and 桁区切り pressed: numbers again.
pub fn f4_f5_csv_saves_shown_text_and_converts_again() {
    let mut s = book();
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    let (bytes, sjis) = s.with(|e, _| {
        let p = e.presentation();
        let slide = p.slides.iter().position(|sl| sl.id == e.current_slide).unwrap();
        let utf8 = ibis_formats::csv::sheet_to_delimited(p, slide, ibis_formats::csv::CsvOptions::default());
        let sjis = ibis_formats::csv::sheet_to_delimited(p, slide, ibis_formats::csv::CsvOptions { encoding: ibis_formats::csv::CsvEncoding::ShiftJis, delimiter: ',' });
        (utf8, sjis)
    });
    let text = String::from_utf8_lossy(&bytes).to_string();
    assert!(text.contains("\"2,000\"") && text.contains("\"1,500\"") && text.contains("-300"), "F4: {text}");
    assert!(sjis.windows(7).any(|w| w == b"\"2,000\""), "F4 Shift_JIS");
    drop(s);
    let path = csv_file("k0197-saved.csv", text.trim_start_matches('\u{feff}'));
    let mut s = ibis_calc::input::with_csv_excel_compat(false, || Scenario::open(&path));
    assert_eq!(s_value(&mut s, "B2"), CellValue::Text("2,000".into()), "F5: read as text");
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "F5");
}

/// E3: the list of number formats (「123」): a format of numbers converts; 標準, 文字列, dates and times do not.
pub fn e3_number_format_list() {
    for (name, code) in crate::toolbar::number_formats() {
        let code = code.as_str();
        let mut s = book();
        select(&mut s, "B2:B4");
        press(&mut s, &Press::Format(code.to_string()));
        let made = matches!(s_value(&mut s, "B2"), CellValue::Number(_));
        assert_eq!(made, ibis_doc_model::number_text::converts(code), "E3 {name} {code}");
    }
}

/// E4: セルの書式設定 (the panel), リアルタイム更新 on (each change at once) and off (適用).
pub fn e4_format_cells_panel() {
    let mut s = book();
    select(&mut s, "B2:B4");
    s.update(|e, _, cx| e.panel_change(StyleChange::NumberFormat("#,##0".into()), cx));
    s.settle();
    assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "E4 live");
    drop(s);
    let mut s = book();
    select(&mut s, "B2:B4");
    s.update(|e, _, cx| e.format_cells_batch(vec![StyleChange::NumberFormat("0%".into()), StyleChange::Bold(true)], cx));
    s.settle();
    assert_eq!((s_value(&mut s, "B2"), format_of(&mut s, "B2")), (CellValue::Number(2000.0), "0%".to_string()), "E4 適用");
}

/// E5: the cell styles 通貨, パーセント, 桁区切り.
pub fn e5_cell_styles() {
    for key in ["currency", "percent", "comma"] {
        let mut s = book();
        select(&mut s, "B2:B4");
        s.update(|e, _, cx| e.apply_cell_style(key, cx));
        s.settle();
        assert_eq!(s_value(&mut s, "B2"), CellValue::Number(2000.0), "E5 {key}");
    }
}

/// E8: every place of the editor that puts a number format on the selected cells goes through the one door (`text_numbers_before`, or `number_edits` for the decimal buttons whose
/// format does not change); the others are in the list below, each with its reason (they put a format on numbers they made themselves, or on what a person typed).
pub fn e8_number_format_goes_through_one_function() {
    let allowed: &[(&str, &str)] = &[
        ("analysis_panel.rs", "the tool's output cells, numbers it wrote"),
        ("autosum.rs", "the format of the summed cells on the new formula"),
        ("cell_edit.rs", "the format typing gives a cell (what was typed is read as typed)"),
        ("clipboard.rs", "a paste puts the copied cells' formats with their values"),
        ("error_check.rs", "数値に変換: the format of what it made a number"),
        ("forecast_sheet.rs", "the forecast's own cells"),
        ("import_text.rs", "テキストファイルの取り込み: the columns' formats with the values it reads"),
        ("series.rs", "連続データ: the numbers it fills"),
        ("text_columns.rs", "区切り位置: the columns' formats with the values it splits"),
        // #252: a macro's `Range.NumberFormat = …` puts the format as Excel's does, which leaves a number stored as text as text (Excel makes it a number only by
        // 数値に変換 or by typing it again); going through the door would change the cells' values where Excel does not.
        ("vba_bridge.rs", "a macro's Range.NumberFormat, as Excel's (text stays text)"),
        // #252: the macro recorder reads the format a command put (a pattern of `match`), and puts none.
        ("vba_ui.rs", "the macro recorder reads the format of a command it records"),
    ];
    let dir = crate::shell::scenario::repo_root().join("crates/ibis-office-xlsx/src");
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || allowed.iter().any(|(f, _)| *f == name) {
            continue;
        }
        let source = std::fs::read_to_string(entry.path()).unwrap();
        for (i, line) in source.lines().enumerate() {
            if !line.contains("StyleChange::NumberFormat(") || line.trim_start().starts_with("//") {
                continue;
            }
            // Through `format_cells` / `panel_change` (which go through the door), or a list of changes handed to one of them.
            let through = ["format_cells(", "panel_change(", "format(StyleChange::NumberFormat", "C::NumberFormat"].iter().any(|w| line.contains(w)) || line.contains("matches!(");
            if !through {
                wrong.push(format!("{name}:{}: {}", i + 1, line.trim()));
            }
        }
    }
    assert!(wrong.is_empty(), "E8: a number format put without the door: {wrong:#?}");
    // The doors themselves ask the one rule.
    let source = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let toolbar = source("toolbar.rs");
    for f in ["pub fn format_cells(", "fn step_decimals(&mut self"] {
        let at = toolbar.find(f).unwrap_or_else(|| panic!("{f}"));
        let body = &toolbar[at..at + 2400];
        assert!(body.contains("text_numbers_before") || body.contains("number_edits"), "E8 {f}");
    }
    assert!(source("custom_format.rs").contains("text_numbers_before"), "E8 format_cells_batch");
    assert!(source("cell_styles.rs").matches("text_numbers_before").count() >= 2, "E8 the cell styles");
}

/// E9: 数値に変換 and the buttons read a text alike (the same function); they differ in what they take (the buttons leave T7 to T9).
pub fn e9_convert_menu_and_buttons_read_alike() {
    let mut s = book();
    select(&mut s, "C2:C3");
    s.update(|e, _, cx| e.convert_text_numbers(cx));
    s.settle();
    let menu = (s_value(&mut s, "C2"), s_value(&mut s, "C3"));
    drop(s);
    let mut s = book();
    select(&mut s, "C2:C3");
    press(&mut s, &Press::Button("comma"));
    assert_eq!((s_value(&mut s, "C2"), s_value(&mut s, "C3")), menu, "E9: the same numbers");
    drop(s);
    let mut s = book();
    select(&mut s, "D2");
    s.update(|e, _, cx| e.convert_text_numbers(cx));
    s.settle();
    assert_eq!(s_value(&mut s, "D2"), CellValue::Number(7.0), "D1 A: 数値に変換 still makes 7 of 007, as Excel");
}

/// B12: a button pressed while the cell is being typed in: the typing is put in as before (read as typed), and the other cells are not looked at (only the cell edited is selected).
pub fn b12_editing_cell_not_converted() {
    let mut s = book();
    s.click_cell("B2");
    s.type_text("abc");
    s.settle();
    assert!(s.with(|e, _| e.cell_edit().is_some()), "B12: typing in B2");
    press(&mut s, &Press::Button("comma"));
    assert_eq!(s_value(&mut s, "B2"), CellValue::Text("abc".into()), "B12: what was typed");
    assert_eq!(s_value(&mut s, "B3"), CellValue::Text("1,500".into()), "B12: the cell below is not selected");
}

/// C3: a reference from another sheet and a conditional format (< 1000: a fill; a text is above every number, so "-300" is not below 1000 until it is a number) follow the numbers made.
pub fn c3_dependents_recalculate() {
    let mut s = book();
    let (first, name) = s.with(|e, _| {
        let wb = e.presentation().workbook.as_ref().unwrap();
        let index = e.presentation().slides.iter().position(|sl| sl.id == e.current_slide).unwrap();
        (e.current_slide, wb.sheets[index].name.clone())
    });
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        let format = ibis_doc_model::ConditionalFormat {
            source_index: None,
            ranges: vec![CellRange { first_row: 1, last_row: 3, first_column: 1, last_column: 1 }],
            rules: vec![ibis_doc_model::CfRule {
                kind: ibis_doc_model::CfKind::CellIs { operator: "lessThan".into(), formulas: vec!["1000".into()] },
                priority: 1,
                stop: false,
                style: Some(ibis_doc_model::CfStyle { fill: Some(ibis_doc_model::Rgb(0xFF0000)), ..Default::default() }),
            }],
        };
        e.run_sheet(vec![Command::Sheet(SheetCommand::AddConditional { sheet: slide, format })], cx);
    });
    s.settle();
    let red = |s: &mut Scenario| {
        s.with(|e, _| {
            // `apply` gives nothing when no rule holds anywhere.
            crate::conditional::apply(sheet_of_slide(e.slide()).unwrap()).is_some_and(|(sheet, _)| sheet.cell(3, 1).is_some_and(|c| sheet.styles[c.style as usize].fill == Some(ibis_doc_model::Rgb(0xFF0000))))
        })
    };
    assert!(!red(&mut s), "before: the text \"-300\" is not below 1000");
    s.menu("xlsx.insert-sheet");
    // SUM leaves text out (a product would read "2000" as a number either way).
    put(&mut s, &[("A1", CellInput::Formula(format!("SUM('{name}'!B2:B4)")))]);
    assert_eq!(s_value(&mut s, "A1"), CellValue::Number(0.0), "before: the text is not summed");
    let other = s.with(|e, _| e.current_slide);
    s.update(|e, window, cx| e.select_slide(first, window, cx));
    s.settle();
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    assert!(red(&mut s), "C3: the conditional format");
    s.update(|e, window, cx| e.select_slide(other, window, cx));
    s.settle();
    assert_eq!(s_value(&mut s, "A1"), CellValue::Number(3200.0), "C3: the other sheet's formula");
}

/// C4: sorted after, the amounts go as numbers (-300, 1500, 2000; as text "1,500" < "-300" < "2000" would not).
pub fn c4_sort_as_numbers() {
    let mut s = book();
    select(&mut s, "B2:B4");
    press(&mut s, &Press::Button("comma"));
    s.update(|e, _, cx| {
        let slide = e.current_slide;
        e.run_sheet(vec![Command::Sheet(SheetCommand::Sort { sheet: slide, range: CellRange { first_row: 1, last_row: 3, first_column: 0, last_column: 4 }, keys: vec![(1, true)], header: false })], cx);
    });
    s.settle();
    assert_eq!((s_value(&mut s, "B2"), s_value(&mut s, "B3"), s_value(&mut s, "B4")), (CellValue::Number(-300.0), CellValue::Number(1500.0), CellValue::Number(2000.0)), "C4");
}
