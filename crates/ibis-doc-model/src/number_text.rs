// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Numbers held as text (a CSV read as text, K0197): how such a text reads as a number, for the green triangle and 数値に変換 (Excel's rule: as typing it), and which of them a number
//! format's button (%, 桁区切り, 通貨, 小数点以下の桁) turns into a number before it formats them (design `tasks/doc/test-design/K0197-csv-number-buttons.md` 3, the user's answer B: the CSV is
//! read as text as before, the button makes the numbers). Every way a number format is put on cells by the person (the buttons, the menus, the list of formats, セルの書式設定, the cell
//! styles, the MCP tool) asks [`number_edits`]: one rule.

use crate::sheet::{CellRange, CellValue, Sheet};
use crate::sheet_command::{CellEdit, CellInput};
use ibis_calc::input::{Typed, parse_input};

/// How a text constant reads when typed (spaces around it left out): the number, and the format typing would give a cell of General (`50%`: `0%`, `¥2,000`: the currency's).
/// `None` when it is not a number, or when it is a date or a time. The rule of the green triangle (数値が文字列として保存されています) and of 数値に変換.
pub fn text_number(text: &str) -> Option<(f64, Option<&'static str>)> {
    let t = text.trim();
    if t.is_empty() {
        return None;
    }
    match parse_input(t, false) {
        Typed::Value(CellValue::Number(n), format) if !format.is_some_and(ibis_calc::numfmt::is_date_format) => Some((n, format)),
        _ => None,
    }
}

/// The number a number format's button makes of a text: [`text_number`], except the texts whose digits would be lost or changed as a number (design 3, T7 to T9): a leading zero (`007`,
/// postal codes, staff numbers), 16 significant digits or more (card numbers: a number keeps 15) and an exponent (`12E3`, a part number). Those keep their text and take the format only.
pub fn button_number(text: &str) -> Option<f64> {
    let (n, _) = text_number(text)?;
    let digits: String = ascii_digits(text);
    if digits.chars().any(|c| c == 'e' || c == 'E') {
        return None;
    }
    // The digits of the number part, as they are written (a sign, a currency, a bracket and the separators left out).
    let mantissa: String = digits.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let integer = mantissa.split('.').next().unwrap_or("");
    if integer.len() > 1 && integer.starts_with('0') {
        return None;
    }
    let significant = mantissa.chars().filter(char::is_ascii_digit).skip_while(|c| *c == '0').count();
    if significant >= 16 {
        return None;
    }
    Some(n)
}

/// `text` with its full-width and Arabic-Indic / Devanagari digits (and full-width letters, `．`) as ASCII.
fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{0660}'..='\u{0669}' => char::from(b'0' + (c as u32 - 0x0660) as u8),
            '\u{06F0}'..='\u{06F9}' => char::from(b'0' + (c as u32 - 0x06F0) as u8),
            '\u{0966}'..='\u{096F}' => char::from(b'0' + (c as u32 - 0x0966) as u8),
            _ => c,
        })
        .collect()
}

/// Whether putting the number format `code` on cells makes numbers of their text numbers: a format of numbers (not 標準, not 文字列 `@`, not a date or a time).
pub fn converts(code: &str) -> bool {
    let code = code.trim();
    !code.is_empty() && !code.eq_ignore_ascii_case("General") && code != "@" && !ibis_calc::numfmt::is_date_format(code)
}

/// The edits that make numbers of the text numbers ([`button_number`]) in `ranges` of `sheet`: the cells a number format's button formats. A formula's cell is not changed. Each cell once,
/// whatever the ranges overlap; the cost follows the cells there are, not the size of the ranges (a whole column).
pub fn number_edits(sheet: &Sheet, ranges: &[CellRange]) -> Vec<CellEdit> {
    let mut seen = std::collections::BTreeSet::new();
    let mut edits = Vec::new();
    for range in ranges {
        for cell in sheet.cells_in_rows(range.first_row, range.last_row) {
            if cell.column < range.first_column || cell.column > range.last_column || cell.formula.is_some() || !seen.insert((cell.row, cell.column)) {
                continue;
            }
            let CellValue::Text(text) = &cell.value else { continue };
            if let Some(n) = button_number(text) {
                edits.push(CellEdit { row: cell.row, column: cell.column, input: CellInput::Value(CellValue::Number(n)) });
            }
        }
    }
    edits.sort_by_key(|e| (e.row, e.column));
    edits
}

/// What goes before the format `changes` on `ranges` of `sheet` (the slide `slide`): the text numbers made numbers, in the same step, when one of the changes is a number format of numbers
/// ([`converts`]); `None` otherwise. The one door of every way a person or a program puts a number format on cells (K0197 E8): put it before the `SetFormat`s.
pub fn before_format(sheet: &Sheet, slide: crate::SlideId, ranges: &[CellRange], changes: &[crate::StyleChange]) -> Option<crate::SheetCommand> {
    if !changes.iter().any(|c| matches!(c, crate::StyleChange::NumberFormat(code) if converts(code))) {
        return None;
    }
    let edits = number_edits(sheet, ranges);
    (!edits.is_empty()).then_some(crate::SheetCommand::SetCells { sheet: slide, edits })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// K0197 T-1: the table of the design's section 3 (T1 to T19).
    #[test]
    fn k0197_which_texts_are_numbers() {
        let yes: &[(&str, f64)] = &[
            ("2000", 2000.0),
            ("1234.5", 1234.5),
            ("0", 0.0),
            ("0.5", 0.5),
            (".5", 0.5),
            ("5.", 5.0),
            (" 2000 ", 2000.0),
            ("-2000", -2000.0),
            ("+2000", 2000.0),
            ("(2000)", -2000.0),
            ("2,000", 2000.0),
            ("1,234,567.5", 1234567.5),
            ("２０００", 2000.0),
            ("－５", -5.0),
            ("１，０００", 1000.0),
            ("٢٠٠٠", 2000.0),
            ("२०००", 2000.0),
            ("¥2,000", 2000.0),
            ("$5", 5.0),
            ("￥2000", 2000.0),
            ("50%", 0.5),
            ("123456789012345", 123456789012345.0),
        ];
        for (text, n) in yes {
            assert_eq!(button_number(text), Some(*n), "{text:?}");
        }
        let long = "1".repeat(32767);
        let no = [
            "2000-", "007", "0123", "-007", "1234567890123456", "411111111111111111", "1E5", "1.2e-3", "12E3", "20,00", "1,2,3", "2026/12/9", "12:30", "12/31", "TRUE", "#N/A", "2000円", "1 234", "1.234,5", "", "   ", long.as_str(),
        ];
        for text in no {
            assert_eq!(button_number(text), None, "{:?}", &text[..text.len().min(20)]);
        }
        // T7 to T9 are numbers to the green triangle and 数値に変換 (D1 A: Excel's rule there).
        for text in ["007", "1234567890123456", "1E5"] {
            assert!(text_number(text).is_some(), "{text}");
        }
    }

    #[test]
    fn k0197_formats_that_convert() {
        for code in ["0%", "#,##0", "\"¥\"#,##0", "0.0", "0.00E+00", "#,##0.00_);[Red](#,##0.00)"] {
            assert!(converts(code), "{code}");
        }
        for code in ["General", "@", "yyyy/m/d", "h:mm", ""] {
            assert!(!converts(code), "{code}");
        }
    }
}
