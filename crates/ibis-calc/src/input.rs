// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! What typing into a cell means, as Excel reads it: a formula, a number
//! (with the number format Excel gives it: `1,234` → `#,##0`, `50%` →
//! `0%`, `2026/9/30` → `yyyy/m/d`…), a logical value, an error, or text.

use crate::value::{CellError, CellValue};

/// Typed text read.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed {
    /// A formula, without the leading `=`.
    Formula(String),
    /// A value, and the number format Excel gives a cell of General that
    /// it is typed into.
    Value(CellValue, Option<&'static str>),
}

/// Where the text comes from. Excel reads a sign-led word (`-x`, `+SUM(1)`)
/// typed into a cell as a formula, but reads the same text from a file or a
/// paste as plain text (a telephone number `+81-90-1234-5678`, `- note`,
/// `-----`). The one rule for that difference lives here, so that changing
/// the rule for typing cannot change the other entrances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputSource {
    /// Typed into a cell (or a dialog field that takes what a cell takes).
    Typed,
    /// Read from a CSV/text file, pasted text, Text to Columns, or a
    /// replacement: data, not an expression.
    Imported,
}

/// A character of the full-width forms of ASCII (`！`..`～`) or the ideographic space.
fn is_fullwidth_ascii(c: char) -> bool {
    ('\u{FF01}'..='\u{FF5E}').contains(&c) || c == '\u{3000}'
}

/// `text` with its full-width ASCII and ideographic spaces made half-width, outside the string literals (`"..."`) of a formula,
/// whose text is kept as it is. `None` if nothing changed.
// limit-ok: sized by the array or the text already held (the cells of the file or of a range), not by a number in an argument
fn narrow_fullwidth(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut in_string = false;
    let mut formula = false;
    for (i, c) in text.chars().enumerate() {
        let n = match c {
            '\u{3000}' => ' ',
            c if ('\u{FF01}'..='\u{FF5E}').contains(&c) => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            c => c,
        };
        if i == 0 {
            formula = n == '=';
        }
        if formula && in_string {
            out.push(c);
            if n == '"' {
                in_string = false;
            }
            continue;
        }
        if formula && n == '"' {
            in_string = true;
        }
        out.push(n);
    }
    (out != text).then_some(out)
}

/// Read what was typed into a cell.
pub fn parse_input(text: &str, date1904: bool) -> Typed {
    parse_input_from(text, date1904, InputSource::Typed)
}

/// Read a field of a text file, pasted text or a replacement result: as
/// `parse_input`, but a sign-led word that is not a number stays text.
pub fn parse_imported(text: &str, date1904: bool) -> Typed {
    parse_input_from(text, date1904, InputSource::Imported)
}

/// Read a string a program gives a cell (the MCP tools, an assistant): a formula exactly when typing it into a cell would enter a
/// formula (`=1+2`, `＝１＋２`; a lone `=` is text; a sign-led word such as `-x` or `+81-90-1234` is text, as in a file or a paste), otherwise the text as it is: `"1,234"` or `"2026/9/30"` stay text, and the program
/// states numbers, logical values and empty cells with the JSON types. The formula rule is `parse_input`'s, so that it cannot differ
/// between typing, pasting and a program.
pub fn parse_program_text(text: &str) -> Typed {
    match parse_input_from(text, false, InputSource::Imported) {
        Typed::Formula(f) => Typed::Formula(f),
        Typed::Value(..) => Typed::Value(CellValue::Text(text.to_string()), None),
    }
}

/// Read `text` as Excel does for an entrance of kind `source`.
// limit-ok: one step: the text is rewritten with half-width characters, which has none left to rewrite
pub fn parse_input_from(text: &str, date1904: bool, source: InputSource) -> Typed {
    // Full-width digits, signs, `％`, `．`, `，`, `＝`…typed (not read from a file): Excel takes what they spell as a number, a
    // date, a time or a formula, and puts it in as the half-width text (#240). Text they do not spell as one stays as it was typed.
    // The digits of Arabic-Indic and Devanagari are numbers as the digits they are (the cell keeps the number, not the script).
    if text.chars().any(|c| matches!(c, '\u{0660}'..='\u{0669}' | '\u{06F0}'..='\u{06F9}' | '\u{0966}'..='\u{096F}'))
        && let Typed::Value(CellValue::Number(n), f) = parse_input_from(&crate::eval::convert::native_digits_to_ascii(text), date1904, source)
    {
        return Typed::Value(CellValue::Number(n), f);
    }
    if text.chars().any(is_fullwidth_ascii)
        && let Some(narrow) = narrow_fullwidth(text)
    {
        // `＠ＳＵＭ（１）`: the `@` is dropped, the rest is the formula (typed).
        if source == InputSource::Typed && let Some(f) = narrow.strip_prefix('@').filter(|f| !f.is_empty()) {
            return Typed::Formula(f.to_string());
        }
        match parse_input_from(&narrow, date1904, source) {
            Typed::Formula(f) if narrow.starts_with('=') => return Typed::Formula(f),
            // `＋１＋２` is `=1+2`, `－１＋２` is `=-1+2` (Excel takes a leading `+` of a formula away).
            Typed::Formula(f) if source == InputSource::Typed => return Typed::Formula(f.strip_prefix('+').map_or(f.clone(), str::to_string)),
            Typed::Value(v @ (CellValue::Number(_) | CellValue::Bool(_)), f) => return Typed::Value(v, f),
            _ => {}
        }
    }
    if let Some(f) = text.strip_prefix('=')
        && !f.is_empty()
    {
        return Typed::Formula(f.to_string());
    }
    // The apostrophe that says "text". (Excel's own when something is typed; in a CSV file Excel keeps it as part of the text, but ibisOffice's own pipelines (the merge's recipient file,
    // the text columns) write it to keep a number-like text as text and read it back here.)
    if let Some(t) = text.strip_prefix('\'') {
        return Typed::Value(CellValue::Text(t.to_string()), None);
    }
    // Only spaces are trimmed (a tab or a no-break space around a number makes it text, as in Excel).
    let t = text.trim_matches([' ', '\u{3000}']);
    if t.is_empty() {
        return Typed::Value(CellValue::Text(text.to_string()), None);
    }
    if t.eq_ignore_ascii_case("TRUE") {
        return Typed::Value(CellValue::Bool(true), None);
    }
    if t.eq_ignore_ascii_case("FALSE") {
        return Typed::Value(CellValue::Bool(false), None);
    }
    if let Some(e) = CellError::parse(t) {
        return Typed::Value(CellValue::Error(e), None);
    }
    // A region of its own (not the legacy reading): numbers, fractions, dates and times by its settings.
    let region = crate::region::current();
    if !region.is_legacy() {
        if let Some(typed) = typed_in_region(t, date1904, &region) {
            return typed;
        }
        if source == InputSource::Typed && text.starts_with(['+', '-']) && text.len() > 1 {
            return Typed::Formula(text.to_string());
        }
        return Typed::Value(CellValue::Text(text.to_string()), None);
    }
    // Plain numbers and their decorations.
    let plain = t.trim_start_matches(['+', '-', '(']);
    if plain.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == '¥' || c == '￥' || c == '$' || c == '%')
        && !t.contains(['/', ':', '年', '月', '日'])
        && let Some(n) = crate::eval::convert::parse_plain_number_text(t)
    {
        let format = if t.contains('%') {
            Some(if t.contains('.') { "0.00%" } else { "0%" })
        } else if t.contains(['¥', '￥']) {
            Some(if t.contains('.') { "\"¥\"#,##0.00;\"¥\"\\-#,##0.00" } else { "\"¥\"#,##0;\"¥\"\\-#,##0" })
        } else if t.contains('$') {
            Some(if t.contains('.') { "\"$\"#,##0.00_);\\(\"$\"#,##0.00\\)" } else { "\"$\"#,##0_);\\(\"$\"#,##0\\)" })
        } else if t.contains(['e', 'E']) {
            Some("0.00E+00")
        } else if t.contains(',') {
            Some(if t.contains('.') { "#,##0.00" } else { "#,##0" })
        } else {
            None
        };
        return Typed::Value(CellValue::Number(n), format);
    }
    // A whole number and a fraction (`1 1/2`): a number in the fraction format.
    if let Some(n) = crate::eval::convert::parse_fraction(t) {
        let denominator = t.rsplit('/').next().map_or(0, str::len);
        return Typed::Value(CellValue::Number(n), Some(if denominator >= 2 { "# ??/??" } else { "# ?/?" }));
    }
    // Dates and times. `12:30PM` with no space before the AM/PM is text, as in Excel (Windows, Japanese; GitHub issue #240).
    let upper = t.to_ascii_uppercase();
    let glued_meridiem = (upper.ends_with("AM") || upper.ends_with("PM")) && upper.contains(':') && upper.chars().rev().nth(2).is_some_and(|c| c.is_ascii_digit());
    if !glued_meridiem && let Some(n) = crate::eval::convert::parse_date_time_typed(t, date1904) {
        return Typed::Value(CellValue::Number(n), Some(typed_date_format(t, n, date1904)));
    }
    // Signed literals have already been read as numbers/dates above. Remaining
    // leading signs introduce an expression, while apostrophe-escaped text was
    // handled before numeric parsing. Preserve the sign as a unary operator.
    if source == InputSource::Typed && text.starts_with(['+', '-']) && text.len() > 1 {
        return Typed::Formula(text.to_string());
    }
    Typed::Value(CellValue::Text(text.to_string()), None)
}

/// The number format Excel gives a cell that a date or a time `t` (read as the serial `n`) is typed into.
fn typed_date_format(t: &str, n: f64, date1904: bool) -> &'static str {
        let has_time = t.contains(':') || t.to_ascii_uppercase().ends_with('M');
        let has_date = n.abs() >= 1.0 || t.contains(['/', '年', '月']);
        let parts = t.split(['/', '-']).filter(|p| !p.is_empty()).count();
        // Two parts that are this year's month and day (`9/30`), not a month and a year.
        let this_year_day = {
            let (y, _, d) = crate::eval::convert::date_from_serial(n as i64, date1904);
            y == crate::eval::convert::current_year() && t.split(['/', '-']).filter(|p| !p.is_empty()).nth(1).and_then(|p| p.trim().parse::<u32>().ok()) == Some(d)
        };
        match (has_date, has_time) {
            (true, true) => "yyyy/m/d h:mm",
            (false, true) if t.to_ascii_uppercase().contains("AM") || t.to_ascii_uppercase().contains("PM") => {
                if t.matches(':').count() >= 2 { "h:mm:ss AM/PM" } else { "h:mm AM/PM" }
            }
            (false, true) => {
                if n < 0.0 {
                    "[h]:mm"
                } else if t.matches(':').count() >= 2 {
                    "h:mm:ss"
                } else {
                    "h:mm"
                }
            }
            _ if t.contains('年') && t.contains('日') => "yyyy\"年\"m\"月\"d\"日\"",
            _ if t.contains('年') => "yyyy\"年\"m\"月\"",
            _ if t.contains('月') => "m\"月\"d\"日\"",
            // 9/30: this year's; the year is not shown.
            _ if parts == 2 && this_year_day => "m\"月\"d\"日\"",
            // Sep/32, 2/29 (February 2029): Excel shows month and year as `Sep-32`.
            _ if parts == 2 => "mmm-yy",
            _ => "yyyy/m/d",
        }
}

/// What typed text is in `region` (not legacy): a number (with the format Excel gives it), a fraction, a date or a time. `None`: text (or a formula, which the caller decides).
fn typed_in_region(t: &str, date1904: bool, region: &crate::region::Region) -> Option<Typed> {
    if let Some(read) = crate::region::read_number(t, region) {
        let decimals = read.decimals;
        let format: Option<String> = if read.percent {
            Some(if decimals { "0.00%" } else { "0%" }.into())
        } else if let Some(sign) = &read.currency {
            let digits = if decimals { "#,##0.00" } else { "#,##0" };
            Some(match sign.as_str() {
                "$" => format!("\"$\"{digits}_);\\(\"$\"{digits}\\)"),
                sign => format!("\"{sign}\"{digits};\"{sign}\"\\-{digits}"),
            })
        } else if read.exponent {
            Some("0.00E+00".into())
        } else if read.grouped {
            Some(if decimals { "#,##0.00" } else { "#,##0" }.into())
        } else {
            None
        };
        let n = read.value;
        return Some(match format {
            Some(f) => Typed::Value(CellValue::Number(n), Some(leak_format(f))),
            None => Typed::Value(CellValue::Number(n), None),
        });
    }
    if let Some(n) = crate::eval::convert::parse_fraction(t) {
        let denominator = t.rsplit('/').next().map_or(0, str::len);
        return Some(Typed::Value(CellValue::Number(n), Some(if denominator >= 2 { "# ??/??" } else { "# ?/?" })));
    }
    // `12:30PM` with no space before the AM/PM is text, as in Excel (Windows, Japanese; GitHub issue #240).
    let upper = t.to_ascii_uppercase();
    let glued_meridiem = (upper.ends_with("AM") || upper.ends_with("PM")) && upper.contains(':') && upper.chars().rev().nth(2).is_some_and(|c| c.is_ascii_digit());
    if glued_meridiem {
        return None;
    }
    let n = crate::region::read_date_time(t, region, date1904)?;
    Some(Typed::Value(CellValue::Number(n), Some(typed_date_format(t, n, date1904))))
}

/// Number formats of the currencies of a region are made once and kept: `Typed` holds a `&'static str`.
fn leak_format(format: String) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static FORMATS: OnceLock<Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut map = FORMATS.get_or_init(Default::default).lock().unwrap();
    if let Some(f) = map.get(&format) {
        return f;
    }
    let leaked: &'static str = Box::leak(format.clone().into_boxed_str());
    map.insert(format, leaked);
    leaked
}

/// The text Excel puts in the edit box and the formula bar for a number in a
/// cell of number format `code`, such that typing it back gives the same
/// number: a date `2026/11/14`, a time `13:30:00`, both `2026/11/14 13:30:00`
/// (the time alone when the serial is below 1 in the 1900 system), a
/// percentage `12%`; any other number as typed, not as shown. A number a
/// date cannot show (negative, 1900/1/0, past 9999/12/31) stays a number.
pub fn number_edit_text(n: f64, code: &str, date1904: bool) -> String {
    use crate::numfmt::{DatePart as D, Token};
    let dec = crate::region::current().decimal;
    let format_num = |v: f64| {
        let s = crate::eval::number_to_text(v);
        if dec == '.' { s } else { s.replace('.', &dec.to_string()) }
    };
    let plain = || format_num(n);
    let parsed = crate::numfmt::parsed(code);
    let Some(section) = parsed.first() else { return plain() };
    if section.invalid || !n.is_finite() {
        return plain();
    }
    if section.is_date() {
        if !(0.0..2_958_466.0).contains(&n) {
            return plain();
        }
        let has_date = section.tokens.iter().any(|t| matches!(t, Token::Date(D::Year(_) | D::Month(_) | D::Day(_) | D::JaDay(_) | D::EraYear(_) | D::Era(_) | D::Buddhist(_))));
        let has_time = section.tokens.iter().any(|t| matches!(t, Token::Date(D::Hour(_) | D::Minute(_) | D::Second(_) | D::SubSecond(_) | D::AmPm(_) | D::ElapsedHours(_) | D::ElapsedMinutes(_) | D::ElapsedSeconds(_))));
        // Whole seconds, as Excel's edit box shows them.
        let total = (n * 86_400.0).round() as i64;
        let (days, secs) = (total.div_euclid(86_400), total.rem_euclid(86_400));
        let serial = days as f64;
        let show_date = date1904 || days >= 1;
        let show_time = has_time || secs != 0;
        // 1900/1/0 of a date format has no text to type back.
        if !show_date && !(show_time && (has_time || !has_date)) {
            return plain();
        }
        let date = || crate::numfmt::format_text_only(&CellValue::Number(serial), "yyyy/m/d", date1904);
        let time = || format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60);
        return match (show_date, show_time) {
            (true, true) => format!("{} {}", date(), time()),
            (true, false) => date(),
            _ => time(),
        };
    }
    if section.tokens.iter().any(|t| matches!(t, Token::Percent)) {
        return format!("{}%", format_num(n * 100.0));
    }
    plain()
}

/// The order of the year, month and day in a date column of a text file
/// (the wizard's 日付: 年月日 / 月日年 / 日月年 …).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateOrder {
    Ymd,
    Mdy,
    Dmy,
    Dym,
    Myd,
    Ydm,
}

impl DateOrder {
    pub const ALL: [DateOrder; 6] = [Self::Ymd, Self::Mdy, Self::Dmy, Self::Dym, Self::Myd, Self::Ydm];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ymd => "YMD",
            Self::Mdy => "MDY",
            Self::Dmy => "DMY",
            Self::Dym => "DYM",
            Self::Myd => "MYD",
            Self::Ydm => "YDM",
        }
    }
}

/// A date written in a fixed order (`3/4/2026`, `26-04-03`, `20260403`),
/// as a serial number; `None` when it is not a date in that order. A year
/// of two digits is 2000-2029 or 1930-1999.
pub fn parse_date_in_order(text: &str, order: DateOrder, date1904: bool) -> Option<f64> {
    let t = text.trim();
    let digits: Vec<i64>;
    let mut widths = Vec::new();
    if t.len() >= 6 && t.chars().all(|c| c.is_ascii_digit()) {
        // No separators: the year is four digits (8 in all) or two (6 in all).
        let year_width = match t.len() {
            8 => 4,
            6 => 2,
            _ => return None,
        };
        let cut = |start: usize, w: usize| t[start..start + w].parse::<i64>().ok();
        let (a, b, c);
        let (wa, wb, wc) = match order {
            DateOrder::Ymd | DateOrder::Ydm => (year_width, 2, 2),
            DateOrder::Mdy | DateOrder::Dmy => (2, 2, year_width),
            DateOrder::Dym | DateOrder::Myd => (2, year_width, 2),
        };
        a = cut(0, wa)?;
        b = cut(wa, wb)?;
        c = cut(wa + wb, wc)?;
        digits = vec![a, b, c];
        widths.extend([wa, wb, wc]);
    } else {
        let parts: Vec<&str> = t.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).collect();
        if parts.len() != 3 || t.chars().any(|c| !(c.is_ascii_digit() || matches!(c, '/' | '-' | '.' | ' '))) {
            return None;
        }
        digits = parts.iter().map(|p| p.parse::<i64>().ok()).collect::<Option<_>>()?;
        widths.extend(parts.iter().map(|p| p.len()));
    }
    let (y, m, d, year_width) = match order {
        DateOrder::Ymd => (digits[0], digits[1], digits[2], widths[0]),
        DateOrder::Ydm => (digits[0], digits[2], digits[1], widths[0]),
        DateOrder::Mdy => (digits[2], digits[0], digits[1], widths[2]),
        DateOrder::Dmy => (digits[2], digits[1], digits[0], widths[2]),
        DateOrder::Myd => (digits[1], digits[0], digits[2], widths[1]),
        DateOrder::Dym => (digits[1], digits[2], digits[0], widths[1]),
    };
    let y = if year_width <= 2 { if y < 30 { 2000 + y } else { 1900 + y } } else { y };
    if !(1..=12).contains(&m) || d < 1 || y < 1900 || y > 9999 {
        return None;
    }
    let days = [31, if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if d > days[(m - 1) as usize] {
        return None;
    }
    Some(crate::eval::convert::serial_from_date(y, m, d, date1904) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_gives_formulas_as_typing_does_and_the_rest_as_text() {
        let text = |t: &str| Typed::Value(CellValue::Text(t.to_string()), None);
        for t in ["=1+2", "＝１＋２", "=  1+2  "] {
            assert!(matches!(parse_program_text(t), Typed::Formula(_)), "{t}");
            assert_eq!(parse_program_text(t), parse_input_from(t, false, InputSource::Imported), "the formula rule is the importing one: {t}");
        }
        for t in ["=", "1,234", "2026/9/30", "50%", "TRUE", "'x", "-x", "plain"] {
            assert_eq!(parse_program_text(t), text(t), "{t}");
        }
    }

    fn value(t: &str) -> (CellValue, Option<&'static str>) {
        match parse_input(t, false) {
            Typed::Value(v, f) => (v, f),
            Typed::Formula(f) => panic!("formula {f}"),
        }
    }

    /// GitHub issue #240: what Excel (Windows, Japanese, Microsoft 365) makes of full-width text typed or pasted into a cell of General format
    /// (tasks/doc/requests/2026-11-16-240-fullwidth-result.md, the table's inputs 0 to 37).
    #[test]
    fn fullwidth_input_as_excel_reads_it_issue_240() {
        use CellValue::{Bool, Number, Text};
        let n = |s: &str| s.to_string();
        // (typed, the value Excel makes), for both typing and pasting.
        let values: Vec<(&str, CellValue)> = vec![
            ("１２３", Number(123.0)),
            ("－１２．５", Number(-12.5)),
            ("＋１２", Number(12.0)),
            ("１，２３４", Number(1234.0)),
            ("１２３４５６７８９０１２３４５６７８９", Number(1.23456789012345e18)),
            ("１２３．", Number(123.0)),
            ("．５", Number(0.5)),
            ("１Ｅ３", Number(1000.0)),
            ("１ｅ３", Number(1000.0)),
            ("１２％", Number(0.12)),
            ("￥１，０００", Number(1000.0)),
            ("＄１２", Number(12.0)),
            ("１２円", Text(n("１２円"))),
            ("（１２）", Number(-12.0)),
            ("(12)", Number(-12.0)),
            ("￥1000", Number(1000.0)),
            ("２０２６／９／３０", Number(46295.0)),
            ("２０２６－９－３０", Number(46295.0)),
            ("１２：３０", Number(0.520833333333333)),
            ("１２：３０：００", Number(0.520833333333333)),
            ("午後１：００", Text(n("午後１：００"))),
            ("２０２６年９月３０日", Number(46295.0)),
            ("１２：３０ＰＭ", Text(n("１２：３０ＰＭ"))),
            ("ＡＢＣ", Text(n("ＡＢＣ"))),
            ("１２３個", Text(n("１２３個"))),
            ("ＴＲＵＥ", Bool(true)),
            ("＃Ｎ／Ａ", Text(n("＃Ｎ／Ａ"))),
            ("１２３　４５６", Text(n("１２３　４５６"))),
            ("０１２３", Number(123.0)),
        ];
        for source in [InputSource::Typed, InputSource::Imported] {
            for (typed, expected) in &values {
                match parse_input_from(typed, false, source) {
                    Typed::Value(v, _) => match (&v, expected) {
                        (Number(a), Number(b)) => assert!((a - b).abs() < 1e-9 * b.abs().max(1.0), "{typed} {source:?}: {a} {b}"),
                        _ => assert_eq!(&v, expected, "{typed} {source:?}"),
                    },
                    Typed::Formula(f) => panic!("{typed} {source:?}: formula {f}"),
                }
            }
        }
        // Formulas.
        for (typed, f) in [("＝１＋２", "1+2"), ("＝ＳＵＭ（Ａ１：Ａ３）", "SUM(A1:A3)"), ("＝\"ＡＢ\"", "\"ＡＢ\"")] {
            for source in [InputSource::Typed, InputSource::Imported] {
                assert_eq!(parse_input_from(typed, false, source), Typed::Formula(f.to_string()), "{typed} {source:?}");
            }
        }
        assert!(matches!(parse_input("＝ａ１", false), Typed::Formula(f) if f.eq_ignore_ascii_case("a1")));
        for (typed, f) in [("＋１＋２", "1+2"), ("－１＋２", "-1+2"), ("＠ＳＵＭ（１）", "SUM(1)")] {
            assert_eq!(parse_input(typed, false), Typed::Formula(f.to_string()), "{typed}");
        }
        // The number formats Excel gives.
        assert_eq!(value("１，２３４").1, Some("#,##0"));
        assert_eq!(value("１２％").1, Some("0%"));
        assert_eq!(value("１Ｅ３").1, Some("0.00E+00"));
        assert_eq!(value("２０２６年９月３０日").1, Some("yyyy\"年\"m\"月\"d\"日\""));
    }

    #[test]
    fn imported_sign_led_text_stays_text() {
        for t in ["+81-90-1234-5678", "- 備考", "-----", "+HYPERLINK(\"x\")", "-x"] {
            assert_eq!(parse_imported(t, false), Typed::Value(CellValue::Text(t.into()), None), "{t}");
            assert!(matches!(parse_input(t, false), Typed::Formula(_)), "typed {t}");
        }
        assert_eq!(parse_imported("-5", false), Typed::Value(CellValue::Number(-5.0), None));
        assert_eq!(parse_imported("=1+1", false), Typed::Formula("1+1".into()));
    }

    #[test]
    fn typing() {
        assert_eq!(parse_input("=SUM(A1:A3)", false), Typed::Formula("SUM(A1:A3)".into()));
        assert_eq!(value("123"), (CellValue::Number(123.0), None));
        assert_eq!(value("1,234"), (CellValue::Number(1234.0), Some("#,##0")));
        assert_eq!(value("50%"), (CellValue::Number(0.5), Some("0%")));
        assert_eq!(value("¥1,000"), (CellValue::Number(1000.0), Some("\"¥\"#,##0;\"¥\"\\-#,##0")));
        assert_eq!(value("2026/9/30"), (CellValue::Number(46295.0), Some("yyyy/m/d")));
        assert_eq!(value("12:30"), (CellValue::Number(0.5208333333333334), Some("h:mm")));
        assert_eq!(value("true"), (CellValue::Bool(true), None));
        assert_eq!(value("'0123"), (CellValue::Text("0123".into()), None));
        assert_eq!(value("abc"), (CellValue::Text("abc".into()), None));
        assert_eq!(value("#N/A"), (CellValue::Error(CellError::NA), None));
        // Full-width (#240).
        assert_eq!(value("１２３"), (CellValue::Number(123.0), None));
        assert_eq!(value("－１２．５"), (CellValue::Number(-12.5), None));
        assert_eq!(value("１，２３４"), (CellValue::Number(1234.0), Some("#,##0")));
        assert_eq!(value("１２％"), (CellValue::Number(0.12), Some("0%")));
        assert_eq!(value("￥１，０００").0, CellValue::Number(1000.0));
        assert_eq!(parse_input("＝ａ１＋１", false), Typed::Formula("a1+1".into()));
        assert_eq!(parse_input("＝\"ＡＢ\"", false), Typed::Formula("\"ＡＢ\"".into()));
        assert_eq!(value("ＡＢＣ"), (CellValue::Text("ＡＢＣ".into()), None));
        assert_eq!(value("１２３個"), (CellValue::Text("１２３個".into()), None));
        // A paste is read as typed (Excel: the table of #240, "貼り付け" = "IME オン入力" for every input).
        assert_eq!(parse_imported("１２３", false), Typed::Value(CellValue::Number(123.0), None));
        assert_eq!(value("1e3"), (CellValue::Number(1000.0), Some("0.00E+00")));
        assert_eq!(value("1234567890123456"), (CellValue::Number(1234567890123450.0), None));
        assert_eq!(value("'1234567890123456"), (CellValue::Text("1234567890123456".into()), None));
        assert_eq!(value("1234567890123456789"), (CellValue::Number(1234567890123450000.0), None));
        assert_eq!(parse_input("-12:00", true), Typed::Value(CellValue::Number(-0.5), Some("[h]:mm")));
        assert_eq!(parse_input("-1904/01/02", true), Typed::Value(CellValue::Number(-1.0), Some("yyyy/m/d")));
    }

    /// #199: the edit text of a date, time, date-time or percentage cell is what Excel shows, and typing it back gives the same number.
    #[test]
    fn issue199_edit_text_round_trips() {
        let cases: &[(f64, &str, bool, &str)] = &[
            (46340.0, "yyyy/m/d", false, "2026/11/14"),
            (46340.0, "yyyy\"年\"m\"月\"d\"日\"", false, "2026/11/14"),
            (46340.0, "m/d", false, "2026/11/14"),
            (0.5625, "h:mm", false, "13:30:00"),
            (0.5625, "h:mm AM/PM", false, "13:30:00"),
            (46340.5625, "yyyy/m/d h:mm", false, "2026/11/14 13:30:00"),
            (46340.5625, "yyyy/m/d", false, "2026/11/14 13:30:00"),
            (1.5, "h:mm", false, "1900/1/1 12:00:00"),
            (1.0, "yyyy/m/d", false, "1900/1/1"),
            (0.0, "yyyy/m/d", false, "0"),
            (0.5, "yyyy/m/d", false, "0.5"),
            (-1.0, "yyyy/m/d", false, "-1"),
            (3000000.0, "yyyy/m/d", false, "3000000"),
            (0.0, "yyyy/m/d", true, "1904/1/1"),
            (0.5, "h:mm", true, "1904/1/1 12:00:00"),
            (45000.0, "yyyy/m/d", true, "2027/3/16"),
            (0.12, "0%", false, "12%"),
            (0.123456, "0.00%", false, "12.3456%"),
            (0.07, "0%", false, "7%"),
            (1234.5, "#,##0.00", false, "1234.5"),
            (12.0, "General", false, "12"),
        ];
        for &(n, code, d1904, want) in cases {
            let got = number_edit_text(n, code, d1904);
            assert_eq!(got, want, "{n} {code} 1904={d1904}");
            match parse_input(&got, d1904) {
                Typed::Value(CellValue::Number(back), _) => assert!((back - n).abs() < 1e-9, "{got} -> {back}, was {n}"),
                other => panic!("{got}: {other:?}"),
            }
        }
    }

    /// #467 T11 (D1 plan A): edit text for numbers & percentages follows the region's decimal separator
    /// so F2 -> Enter roundtrips cleanly as a number instead of turning into text.
    #[test]
    fn issue467_t11_number_edit_text_follows_region() {
        let pl = crate::region::Region::from_settings("pl-PL", ',', '\u{00A0}', "3;0", ';', DateOrder::Dmy, '.', "zł");
        let de = crate::region::Region::named("de-DE").expect("de-DE");
        for region in [pl, de] {
            crate::region::with_region(region.clone(), || {
                for (n, code, want) in [
                    (1.5, "General", "1,5"),
                    (1234.5, "#,##0.00", "1234,5"),
                    (0.125, "0.0%", "12,5%"),
                    (12.0, "General", "12"),
                ] {
                    let got = number_edit_text(n, code, false);
                    assert_eq!(got, want, "{}: {n} {code}", region.name);
                    match parse_input(&got, false) {
                        Typed::Value(CellValue::Number(back), _) => assert!((back - n).abs() < 1e-9, "{}: {got} -> {back}", region.name),
                        other => panic!("{}: {got} parsed as {other:?}", region.name),
                    }
                }
            });
        }
    }

    #[test]
    fn signed_formula_entry_preserves_typed_literals() {
        for text in ["+A1", "-A1", "+SUM(A1:A3)", "-2^2", "+1+2"] {
            assert_eq!(parse_input(text,false),Typed::Formula(text.to_string()));
        }
        assert_eq!(value("-123"),(CellValue::Number(-123.),None));
        assert_eq!(value("+123"),(CellValue::Number(123.),None));
        assert_eq!(value("-50%"),(CellValue::Number(-0.5),Some("0%")));
        assert_eq!(value("'+A1"),(CellValue::Text("+A1".into()),None));
    }

    #[test]
    fn dates_in_a_chosen_order() {
        let d = |t: &str, o| parse_date_in_order(t, o, false);
        assert_eq!(d("2026/4/3", DateOrder::Ymd), Some(46115.0));
        assert_eq!(d("4/3/2026", DateOrder::Mdy), Some(46115.0));
        assert_eq!(d("3/4/2026", DateOrder::Dmy), Some(46115.0));
        assert_eq!(d("03.04.26", DateOrder::Dmy), Some(46115.0));
        assert_eq!(d("20260403", DateOrder::Ymd), Some(46115.0));
        assert_eq!(d("040326", DateOrder::Mdy), Some(46115.0));
        assert_eq!(d("26-04-03", DateOrder::Ymd), Some(46115.0));
        assert_eq!(d("3/2026/4", DateOrder::Dym), Some(46115.0));
        assert_eq!(d("13/1/2026", DateOrder::Mdy), None);
        assert_eq!(d("31/2/2026", DateOrder::Dmy), None);
        assert_eq!(d("abc", DateOrder::Ymd), None);
        assert_eq!(d("2026/4", DateOrder::Ymd), None);
        assert_eq!(d("1/2/99", DateOrder::Mdy), Some(36162.0));
    }
}

// ---- How a text file's fields are typed (K0149) ----------------------------------------------------------------------------------------------------------------

/// The app's answer to "does opening a CSV or TSV read each field as Excel would" (the setting `xlsx.csv.excel-compat`): given once at the start by the application (`set_csv_excel_compat_source`),
/// asked each time a text file is read. With none given (a library, a tool, a test: nobody asked) the answer is yes, as it always was; the application's setting is off until the user turns it on.
static CSV_EXCEL_COMPAT_SOURCE: std::sync::OnceLock<fn() -> bool> = std::sync::OnceLock::new();

ibis_tls::thread_local! {
    /// What a test (`with_csv_excel_compat`) chose for the thread, ahead of the application's setting.
    static CSV_EXCEL_COMPAT_OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The application tells where the setting is (once; a second call does nothing).
pub fn set_csv_excel_compat_source(source: fn() -> bool) {
    let _ = CSV_EXCEL_COMPAT_SOURCE.set(source);
}

/// Runs `f` with the setting taken as `on` on this thread (for a test).
pub fn with_csv_excel_compat<R>(on: bool, f: impl FnOnce() -> R) -> R {
    struct Restore(Option<bool>);
    impl Drop for Restore {
        fn drop(&mut self) {
            CSV_EXCEL_COMPAT_OVERRIDE.with(|c| c.set(self.0));
        }
    }
    let _restore = Restore(CSV_EXCEL_COMPAT_OVERRIDE.with(|c| c.replace(Some(on))));
    f()
}

/// How the fields of a CSV or TSV are typed when it is read as a table: the one place that decides (K0149, 2026-12-02). Taken once on the thread that opens the file (`CsvTyping::current()`) and passed to
/// whatever reads the fields (it may run on another thread).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvTyping {
    excel: bool,
}

impl CsvTyping {
    /// The setting now (the test's choice on this thread, else the application's, else Excel's way).
    pub fn current() -> Self {
        let excel = CSV_EXCEL_COMPAT_OVERRIDE.with(|c| c.get()).unwrap_or_else(|| CSV_EXCEL_COMPAT_SOURCE.get().is_none_or(|source| source()));
        Self { excel }
    }

    /// Excel's way (a date, a number, a formula where the text reads as one): for data a program makes itself, not for a user's file.
    pub const EXCEL: Self = Self { excel: true };

    /// Whether the fields are read as Excel would.
    pub fn is_excel(self) -> bool {
        self.excel
    }

    /// A field of a text file as a cell takes it: as typed in (`parse_imported`) with Excel's way; else the text as it is (`007` stays `007`, `=A1+B1` is text, `12/31` is not a date).
    pub fn parse(self, field: &str, date1904: bool) -> Typed {
        if self.excel { parse_imported(field, date1904) } else { Typed::Value(CellValue::Text(field.to_string()), None) }
    }

    /// A field of a text file as a value of a table a query reads (a CSV of the SQL panel or of a dataset): a number when the text is one (Excel's way), else the text; with the setting off, the text.
    /// An empty field is empty.
    pub fn table_value(self, field: &str) -> CellValue {
        if field.is_empty() {
            return CellValue::Empty;
        }
        let text = || CellValue::Text(field.chars().take(32_767).collect());
        if !self.excel {
            return text();
        }
        field.trim().parse::<f64>().ok().filter(|n| n.is_finite()).map(CellValue::Number).unwrap_or_else(text)
    }
}
