// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A workbook written as an OpenDocument spreadsheet (`.ods`), from the
//! ODF 1.2 specification: the sheets, cells (values, formulas with the value
//! last calculated, hyperlinks), merged cells, column widths and row heights,
//! the cell formats and the number formats Excel's codes name.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ibis_doc_model::{BorderLine, CellAlign, CellKind, CellUnderline, CellValue, CellVerticalAlign, Presentation, Sheet, SheetState, sheet_calc::sheet_of_slide};

mod chart;
mod features;
mod merge_rows;

/// The longest run of covered cells, down and across, written as one. This program's reader (`ods.rs`) gives the format of the merge's first cell to as many cells of a
/// run as this: a longer merge has its borders to the end in runs of them.
const COVERED_ROWS: u32 = 2048;
const COVERED_COLUMNS: u32 = 1024;

mod shapes;

use ibis_formats::Error;

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn cm(emu: i64) -> String {
    format!("{:.4}cm", emu as f64 / 360_000.0)
}

fn column_letters(mut n: u32) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out
}

// ------------------------------------------------------------- formulas

fn sheet_part(name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if plain { format!("${name}") } else { format!("$'{}'", name.replace('\'', "''")) }
}

/// Sheet name for `table:end-cell-address` / `table:print-ranges` (no leading `$`, per ODF 1.3 & Excel 365).
fn sheet_addr_name(name: &str) -> String {
    let plain = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    if plain { name.to_string() } else { format!("'{}'", name.replace('\'', "''")) }
}

/// An Excel cell reference (`$A$1`) at `chars[i..]`: its length.
fn cell_at(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if chars.get(j) == Some(&'$') {
        j += 1;
    }
    let letters = j;
    while chars.get(j).is_some_and(|c| c.is_ascii_uppercase()) {
        j += 1;
    }
    if j == letters || j - letters > 3 {
        return None;
    }
    if chars.get(j) == Some(&'$') {
        j += 1;
    }
    let digits = j;
    while chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
        j += 1;
    }
    (j > digits).then_some(j - i)
}

/// Full-column reference (`A:A`, `$B:$D`) at `chars[i..]`: `(first, second, total_len)`.
fn col_range_at(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let col_part = |mut j: usize| -> Option<(String, usize)> {
        let s = j;
        if chars.get(j) == Some(&'$') {
            j += 1;
        }
        let letters = j;
        while chars.get(j).is_some_and(|c| c.is_ascii_uppercase()) {
            j += 1;
        }
        if j == letters || j - letters > 3 || chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
            return None;
        }
        Some((chars[s..j].iter().collect(), j))
    };
    let (a, j1) = col_part(i)?;
    if chars.get(j1) != Some(&':') {
        return None;
    }
    let (b, j2) = col_part(j1 + 1)?;
    if chars.get(j2).is_some_and(|n| n.is_alphanumeric() || *n == '_' || *n == '(' || *n == '.') {
        return None;
    }
    Some((a, b, j2 - i))
}

/// Full-row reference (`1:3`, `$2:$5`) at `chars[i..]`: `(first, second, total_len)`.
fn row_range_at(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let row_part = |mut j: usize| -> Option<(String, usize)> {
        let s = j;
        if chars.get(j) == Some(&'$') {
            j += 1;
        }
        let digits = j;
        while chars.get(j).is_some_and(|c| c.is_ascii_digit()) {
            j += 1;
        }
        if j == digits || chars.get(j).is_some_and(|c| c.is_ascii_alphabetic()) {
            return None;
        }
        Some((chars[s..j].iter().collect(), j))
    };
    let (a, j1) = row_part(i)?;
    if chars.get(j1) != Some(&':') {
        return None;
    }
    let (b, j2) = row_part(j1 + 1)?;
    if chars.get(j2).is_some_and(|n| n.is_alphanumeric() || *n == '_' || *n == '(' || *n == '.') {
        return None;
    }
    Some((a, b, j2 - i))
}

/// An Excel formula (without `=`) as an OpenFormula one (`of:=…`).
pub(crate) fn formula_to_odf(formula: &str) -> String {
    formula_to_odf_with_sheets(formula, &[])
}

/// An Excel formula (without `=`) as an OpenFormula one (`of:=…`), resolving 3D sheet ranges,
/// array constants (`{1,2;3,4}` → `{1;2|3;4}`), and full-column/full-row references (ODF-S3).
pub(crate) fn formula_to_odf_with_sheets(formula: &str, sheet_names: &[String]) -> String {
    // The implicit intersection operator `@` (GitHub issue #345) is `COM.MICROSOFT.SINGLE(...)` in the file Excel 365 writes.
    let singled;
    let formula = if formula.contains('@') {
        singled = ibis_calc::formula::to_file(formula).replace("_xlfn.SINGLE(", "COM.MICROSOFT.SINGLE(").replace("_xlfn.", "").replace("_xlws.", "");
        singled.as_str()
    } else {
        formula
    };
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::from("of:=");
    let mut i = 0;
    let mut array_depth = 0usize;
    // Of each open parenthesis, whether it holds the arguments of a function.
    let mut calls: Vec<bool> = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        let prev_word = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '.');
        if c == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        out.push('"');
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i += 1;
            continue;
        }
        if c == '{' {
            array_depth += 1;
            out.push('{');
            i += 1;
            continue;
        }
        if c == '}' {
            array_depth = array_depth.saturating_sub(1);
            out.push('}');
            i += 1;
            continue;
        }
        if c == '(' || c == ')' {
            if c == '(' {
                calls.push(prev_word || (i > 0 && chars[i - 1] == ')'));
            } else {
                calls.pop();
            }
            out.push(c);
            i += 1;
            continue;
        }
        if c == ',' {
            // Between references and not arguments it joins them (`Sheet1!A1,Sheet1!B2` as a name, `AREAS((A1,B2))`): `~`, ODF 1.3 part 4 6.4.13.
            out.push(if array_depth > 0 || calls.last() == Some(&true) { ';' } else { '~' });
            i += 1;
            continue;
        }
        if c == ';' && array_depth > 0 {
            out.push('|');
            i += 1;
            continue;
        }
        if prev_word {
            out.push(c);
            i += 1;
            continue;
        }
        // An optional single sheet name or 3D sheet range (`Sheet1:Sheet3!`, `'S 1:S 3'!`) and `!`.
        let mut start = i;
        let mut sheet: Option<(String, Option<String>)> = None;
        if c == '\'' {
            let mut j = i + 1;
            let mut name = String::new();
            while j < chars.len() {
                if chars[j] == '\'' {
                    if chars.get(j + 1) == Some(&'\'') {
                        name.push('\'');
                        j += 2;
                        continue;
                    }
                    break;
                }
                name.push(chars[j]);
                j += 1;
            }
            if chars.get(j + 1) == Some(&'!') {
                let parsed = if !sheet_names.iter().any(|s| s == &name)
                    && let Some((s1, s2)) = name.split_once(':')
                    && sheet_names.iter().any(|s| s == s1)
                    && sheet_names.iter().any(|s| s == s2)
                {
                    (s1.to_string(), Some(s2.to_string()))
                } else {
                    (name, None)
                };
                sheet = Some(parsed);
                start = j + 2;
            }
        } else if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < chars.len() && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '.') {
                j += 1;
            }
            if chars.get(j) == Some(&'!') {
                sheet = Some((chars[i..j].iter().collect(), None));
                start = j + 1;
            } else if chars.get(j) == Some(&':') && ibis_calc::formula::parser::parse_cell(&chars[i..j].iter().collect::<String>()).is_none() {
                // (`A2:Data!A6` is a range from the cell A2, not the sheets A2 to Data: K0332.)
                let mut k = j + 1;
                while k < chars.len() && (chars[k].is_alphanumeric() || chars[k] == '_' || chars[k] == '.') {
                    k += 1;
                }
                if k > j + 1 && chars.get(k) == Some(&'!') {
                    sheet = Some((chars[i..j].iter().collect(), Some(chars[j + 1..k].iter().collect())));
                    start = k + 1;
                }
            }
        }
        if let Some(len) = cell_at(&chars, start) {
            let end = start + len;
            let mut tail = end;
            let mut second = None;
            if chars.get(end) == Some(&':')
                && let Some(l2) = cell_at(&chars, end + 1)
            {
                second = Some(chars[end + 1..end + 1 + l2].iter().collect::<String>());
                tail = end + 1 + l2;
            }
            // A function name (`LOG10(`) or a longer word is not a reference.
            let next = chars.get(tail);
            if next.is_none_or(|n| !(n.is_alphanumeric() || *n == '_' || *n == '(' || *n == '.')) {
                let first: String = chars[start..end].iter().collect();
                out.push('[');
                match &sheet {
                    Some((s1, Some(s2))) => {
                        let s2_cell = second.as_deref().unwrap_or(&first);
                        out.push_str(&format!("{}.{first}:{}.{s2_cell}", sheet_part(s1), sheet_part(s2)));
                    }
                    Some((s, None)) => {
                        out.push_str(&format!("{}.{first}", sheet_part(s)));
                        if let Some(s2) = second {
                            out.push_str(&format!(":.{s2}"));
                        }
                    }
                    None => {
                        out.push('.');
                        out.push_str(&first);
                        if let Some(s2) = second {
                            out.push_str(&format!(":.{s2}"));
                        }
                    }
                }
                out.push(']');
                i = tail;
                continue;
            }
        }
        // Full-column (`A:A`, `Sheet2!$B:$D`) or full-row (`1:3`, `Sheet2!$1:$3`) reference.
        if let Some((a, b, len)) = col_range_at(&chars, start).or_else(|| row_range_at(&chars, start)) {
            out.push('[');
            match &sheet {
                Some((s1, Some(s2))) => out.push_str(&format!("{}.{a}:{}.{b}", sheet_part(s1), sheet_part(s2))),
                Some((s, None)) => out.push_str(&format!("{}.{a}:.{b}", sheet_part(s))),
                None => out.push_str(&format!(".{a}:.{b}")),
            }
            out.push(']');
            i = start + len;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

// ---------------------------------------------------------- number formats

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Number,
    Currency,
    Scientific,
    Percent,
    Date,
    Time,
}

/// Split an Excel number format code into sections at `;` outside `"..."` and `[...]`.
fn split_format_sections(code: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = code.as_bytes();
    let mut start = 0;
    let mut i = 0;
    let mut in_quote = false;
    let mut in_bracket = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if !in_quote && !in_bracket => {
                i += 2;
                continue;
            }
            b'"' if !in_bracket => in_quote = !in_quote,
            b'[' if !in_quote => in_bracket = true,
            b']' if !in_quote => in_bracket = false,
            b';' if !in_quote && !in_bracket => {
                out.push(&code[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&code[start..]);
    out
}

/// One section of an Excel number format as an ODF data-style inner body + metadata (`tag`, `attrs`, `kind`).
fn single_section_parts(section: &str) -> Option<(&'static str, String, String, Kind)> {
    if section.is_empty() || section.eq_ignore_ascii_case("general") || section == "@" {
        return None;
    }
    let chars: Vec<char> = section.chars().collect();
    let mut parts = String::new();
    let (mut has_date, mut has_time, mut has_number, mut percent, mut currency, mut scientific) = (false, false, false, false, false, false);
    let mut elapsed_time = false;
    let mut color_prop = String::new();
    let mut i = 0;
    let (mut int_digits, mut decimals, mut grouping, mut exp_digits) = (0usize, 0usize, false, 0usize);
    let mut seen_point = false;
    let mut last_hour = false;
    let text = |s: &str| format!("<number:text>{}</number:text>", esc(s));
    let mut number_at: Option<usize> = None;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '"' => {
                let mut j = i + 1;
                let mut s = String::new();
                while j < chars.len() && chars[j] != '"' {
                    s.push(chars[j]);
                    j += 1;
                }
                parts.push_str(&text(&s));
                i = j + 1;
            }
            '\\' => {
                if let Some(n) = chars.get(i + 1) {
                    parts.push_str(&text(&n.to_string()));
                }
                i += 2;
            }
            '[' => {
                let mut j = i + 1;
                let mut s = String::new();
                while j < chars.len() && chars[j] != ']' {
                    s.push(chars[j]);
                    j += 1;
                }
                let lower = s.to_ascii_lowercase();
                if let Some(sym) = s.strip_prefix('$') {
                    let symbol = sym.split('-').next().unwrap_or("");
                    if !symbol.is_empty() {
                        currency = true;
                        parts.push_str(&format!("<number:currency-symbol>{}</number:currency-symbol>", esc(symbol)));
                    }
                } else if lower == "h" || lower == "hh" {
                    has_time = true;
                    elapsed_time = true;
                    last_hour = true;
                    parts.push_str(if lower.len() >= 2 { "<number:hours number:style=\"long\"/>" } else { "<number:hours/>" });
                } else if lower == "m" || lower == "mm" {
                    has_time = true;
                    elapsed_time = true;
                    parts.push_str(if lower.len() >= 2 { "<number:minutes number:style=\"long\"/>" } else { "<number:minutes/>" });
                } else if lower == "s" || lower == "ss" {
                    has_time = true;
                    elapsed_time = true;
                    parts.push_str(if lower.len() >= 2 { "<number:seconds number:style=\"long\"/>" } else { "<number:seconds/>" });
                } else {
                    let hex_color = match lower.as_str() {
                        "red" => Some("#FF0000"),
                        "blue" => Some("#0000FF"),
                        "green" => Some("#00FF00"),
                        "cyan" => Some("#00FFFF"),
                        "magenta" => Some("#FF00FF"),
                        "yellow" => Some("#FFFF00"),
                        "white" => Some("#FFFFFF"),
                        "black" => Some("#000000"),
                        _ => None,
                    };
                    if let Some(hex) = hex_color {
                        color_prop = format!("<style:text-properties fo:color=\"{hex}\"/>");
                    }
                }
                i = j + 1;
            }
            '$' | '¥' | '€' | '£' => {
                currency = true;
                parts.push_str(&format!("<number:currency-symbol>{}</number:currency-symbol>", esc(&c.to_string())));
                i += 1;
            }
            '0' | '#' | '?' => {
                has_number = true;
                if number_at.is_none() {
                    number_at = Some(parts.len());
                    parts.push('\u{1}');
                }
                if seen_point {
                    decimals += 1;
                } else if c == '0' {
                    int_digits += 1;
                }
                i += 1;
            }
            ',' if has_number && chars.get(i + 1).is_some_and(|n| matches!(n, '#' | '0' | '?')) => {
                grouping = true;
                i += 1;
            }
            ',' if has_number => {
                i += 1;
            }
            '.' if has_number || chars.get(i + 1).is_some_and(|n| matches!(n, '0' | '#' | '?')) => {
                seen_point = true;
                if number_at.is_none() {
                    number_at = Some(parts.len());
                    parts.push('\u{1}');
                    has_number = true;
                }
                i += 1;
            }
            '%' => {
                percent = true;
                i += 1;
            }
            'E' | 'e' if has_number && chars.get(i + 1).is_some_and(|n| *n == '+' || *n == '-') => {
                scientific = true;
                i += 2;
                while chars.get(i).is_some_and(|n| matches!(n, '0' | '#')) {
                    exp_digits += 1;
                    i += 1;
                }
            }
            'y' | 'Y' => {
                let n = chars[i..].iter().take_while(|x| x.eq_ignore_ascii_case(&'y')).count();
                parts.push_str(&format!("<number:year{}/>", if n >= 3 { " number:style=\"long\"" } else { "" }));
                has_date = true;
                i += n;
            }
            'd' | 'D' => {
                let n = chars[i..].iter().take_while(|x| x.eq_ignore_ascii_case(&'d')).count();
                parts.push_str(&match n {
                    1 => "<number:day/>".into(),
                    2 => "<number:day number:style=\"long\"/>".to_string(),
                    3 => "<number:day-of-week/>".into(),
                    _ => "<number:day-of-week number:style=\"long\"/>".into(),
                });
                has_date = true;
                i += n;
            }
            'm' | 'M' => {
                let n = chars[i..].iter().take_while(|x| x.eq_ignore_ascii_case(&'m')).count();
                let after = chars[i + n..].iter().find(|x| x.is_ascii_alphabetic()).copied();
                let minutes = last_hour || after.is_some_and(|x| x.eq_ignore_ascii_case(&'s'));
                if minutes {
                    parts.push_str(&format!("<number:minutes{}/>", if n >= 2 { " number:style=\"long\"" } else { "" }));
                    has_time = true;
                } else {
                    parts.push_str(&match n {
                        1 => "<number:month/>".into(),
                        2 => "<number:month number:style=\"long\"/>".to_string(),
                        3 => "<number:month number:textual=\"true\"/>".into(),
                        _ => "<number:month number:textual=\"true\" number:style=\"long\"/>".into(),
                    });
                    has_date = true;
                }
                last_hour = false;
                i += n;
            }
            'h' | 'H' => {
                let n = chars[i..].iter().take_while(|x| x.eq_ignore_ascii_case(&'h')).count();
                parts.push_str(&format!("<number:hours{}/>", if n >= 2 { " number:style=\"long\"" } else { "" }));
                has_time = true;
                last_hour = true;
                i += n;
            }
            's' | 'S' => {
                let n = chars[i..].iter().take_while(|x| x.eq_ignore_ascii_case(&'s')).count();
                parts.push_str(&format!("<number:seconds{}/>", if n >= 2 { " number:style=\"long\"" } else { "" }));
                has_time = true;
                i += n;
            }
            'A' | 'a' if section[section.char_indices().nth(i).map_or(0, |x| x.0)..].to_ascii_uppercase().starts_with("AM/PM") => {
                parts.push_str("<number:am-pm/>");
                i += 5;
            }
            'G' | 'g' if section[section.char_indices().nth(i).map_or(0, |x| x.0)..].to_ascii_lowercase().starts_with("general") => {
                number_at = Some(parts.len());
                parts.push('\u{1}');
                has_number = true;
                i += 7;
            }
            '_' | '*' => i += 2,
            _ => {
                parts.push_str(&text(&c.to_string()));
                i += 1;
            }
        }
    }
    let number = if scientific {
        format!(
            "<number:scientific-number number:decimal-places=\"{decimals}\" number:min-integer-digits=\"{}\" number:min-exponent-digits=\"{}\"/>",
            int_digits.max(1),
            exp_digits.max(2)
        )
    } else {
        format!(
            "<number:number number:decimal-places=\"{decimals}\" number:min-integer-digits=\"{}\"{}/>",
            int_digits.max(if decimals > 0 { 0 } else { 1 }).max(usize::from(int_digits > 0)),
            if grouping { " number:grouping=\"true\"" } else { "" }
        )
    };
    let body = parts.replace('\u{1}', &number);
    let (tag, kind) = if has_date {
        ("date-style", Kind::Date)
    } else if has_time {
        ("time-style", Kind::Time)
    } else if percent {
        ("percentage-style", Kind::Percent)
    } else if currency && has_number {
        ("currency-style", Kind::Currency)
    } else if scientific {
        ("number-style", Kind::Scientific)
    } else if has_number {
        ("number-style", Kind::Number)
    } else if !body.is_empty() {
        ("number-style", Kind::Number)
    } else {
        return None;
    };
    let body = if kind == Kind::Percent { format!("{color_prop}{body}<number:text>%</number:text>") } else { format!("{color_prop}{body}") };
    let attrs = if kind == Kind::Time && elapsed_time { " number:truncate-on-overflow=\"false\"".to_string() } else { String::new() };
    Some((tag, attrs, body, kind))
}

/// The data style XML (possibly multiple sub-styles + main style with `<style:map>` for multi-section
/// Excel codes, ODF-S5) named `name`, and the primary value kind.
pub(super) fn data_style_named(code: &str, name: &str) -> Option<(String, Kind)> {
    let sections = split_format_sections(code);
    let first = sections.first().copied().unwrap_or("");
    let (tag, attrs, body, kind) = single_section_parts(first)?;
    if sections.len() == 1 {
        return Some((format!("<number:{tag} style:name=\"{name}\"{attrs}>{body}</number:{tag}>"), kind));
    }
    let neg_sec = sections.get(1).copied().unwrap_or("");
    let zero_sec = sections.get(2).copied();
    let text_sec = sections.get(3).copied();
    let neg_name = format!("{name}N");
    let neg_xml = single_section_parts(neg_sec).map(|(nt, na, nb, _)| format!("<number:{nt} style:name=\"{neg_name}\"{na}>{nb}</number:{nt}>"));
    if zero_sec.is_none() {
        // 2 sections (`pos;neg`): main style holds positive body + `style:map value()<0` -> neg sub-style.
        let mut xml = String::new();
        let mut map = String::new();
        if let Some(nxml) = neg_xml {
            xml.push_str(&nxml);
            map.push_str(&format!("<style:map style:condition=\"value()&lt;0\" style:apply-style-name=\"{neg_name}\"/>"));
        }
        xml.push_str(&format!("<number:{tag} style:name=\"{name}\"{attrs}>{body}{map}</number:{tag}>"));
        return Some((xml, kind));
    }
    // 3 or 4 sections (`pos;neg;zero[;text]`): emit sub-styles `P`, `N`, (and `Z` when 4 sections) + main style
    // matching both Excel 365 and `ods.rs:484-490`.
    let pos_name = format!("{name}P");
    let mut xml = format!("<number:{tag} style:name=\"{pos_name}\"{attrs}>{body}</number:{tag}>");
    let mut maps = format!("<style:map style:condition=\"value()&gt;0\" style:apply-style-name=\"{pos_name}\"/>");
    if let Some(nxml) = neg_xml {
        xml.push_str(&nxml);
        maps.push_str(&format!("<style:map style:condition=\"value()&lt;0\" style:apply-style-name=\"{neg_name}\"/>"));
    }
    let zero_str = zero_sec.unwrap_or("");
    if let Some(t_sec) = text_sec {
        let zero_name = format!("{name}Z");
        if let Some((zt, za, zb, _)) = single_section_parts(zero_str) {
            xml.push_str(&format!("<number:{zt} style:name=\"{zero_name}\"{za}>{zb}</number:{zt}>"));
            maps.push_str(&format!("<style:map style:condition=\"value()=0\" style:apply-style-name=\"{zero_name}\"/>"));
        }
        let tbody = single_section_parts(t_sec).map(|(_, _, b, _)| b).unwrap_or_default();
        xml.push_str(&format!("<number:text-style style:name=\"{name}\">{tbody}{maps}</number:text-style>"));
    } else {
        let (zt, za, zb) = single_section_parts(zero_str)
            .map(|(t, a, b, _)| (t, a, b))
            .unwrap_or(("number-style", String::new(), String::new()));
        xml.push_str(&format!("<number:{zt} style:name=\"{name}\"{za}>{zb}{maps}</number:{zt}>"));
    }
    Some((xml, kind))
}

#[cfg(test)]
fn data_style(code: &str) -> Option<(String, Kind)> {
    data_style_named(code, "NAME")
}

// ------------------------------------------------------------------ write

fn border_text(b: &Option<ibis_doc_model::Border>) -> String {
    match b {
        None => "none".into(),
        Some(b) => {
            let (width, style) = match b.line {
                BorderLine::Hair => ("0.2pt", "solid"),
                BorderLine::Thin => ("0.75pt", "solid"),
                BorderLine::Medium | BorderLine::MediumDashed | BorderLine::MediumDashDot | BorderLine::MediumDashDotDot => ("1.5pt", "solid"),
                BorderLine::Thick => ("2.5pt", "solid"),
                BorderLine::Double => ("2.25pt", "double"),
                BorderLine::Dotted => ("0.75pt", "dotted"),
                BorderLine::Dashed | BorderLine::DashDot | BorderLine::DashDotDot | BorderLine::SlantDashDot => ("0.75pt", "dashed"),
            };
            format!("{width} {style} #{:06X}", b.color.0)
        }
    }
}

fn text_xml(text: &str, link: Option<&str>) -> String {
    let mut body = String::new();
    let mut spaces = 0;
    let flush = |body: &mut String, spaces: &mut usize| {
        if *spaces > 0 {
            body.push_str(&format!("<text:s text:c=\"{}\"/>", spaces));
            *spaces = 0;
        }
    };
    let mut first_char = true;
    for c in text.chars() {
        match c {
            ' ' if first_char || spaces > 0 => spaces += 1,
            ' ' => body.push(' '),
            '\t' => {
                flush(&mut body, &mut spaces);
                body.push_str("<text:tab/>");
            }
            '\n' => {
                flush(&mut body, &mut spaces);
                body.push_str("<text:line-break/>");
            }
            '\r' => {}
            c => {
                // A run of spaces: the first stays a space, the rest are counted.
                if spaces > 0 {
                    body.push(' ');
                    spaces -= 1;
                    flush(&mut body, &mut spaces);
                }
                body.push_str(&esc(&c.to_string()));
            }
        }
        first_char = false;
    }
    if spaces > 0 {
        body.push(' ');
        spaces -= 1;
        flush(&mut body, &mut spaces);
    }
    match link {
        Some(l) => format!("<text:p><text:a xlink:href=\"{}\">{body}</text:a></text:p>", esc(l)),
        None => format!("<text:p>{body}</text:p>"),
    }
}

/// Encode plain text segment with ODF space/tab/line-break rules (used inside `<text:span>` for rich text cells, ODF-S5).
fn inline_text_xml(text: &str) -> String {
    let mut body = String::new();
    let mut spaces = 0;
    let flush = |body: &mut String, spaces: &mut usize| {
        if *spaces > 0 {
            body.push_str(&format!("<text:s text:c=\"{}\"/>", spaces));
            *spaces = 0;
        }
    };
    let mut first_char = true;
    for c in text.chars() {
        match c {
            ' ' if first_char || spaces > 0 => spaces += 1,
            ' ' => body.push(' '),
            '\t' => {
                flush(&mut body, &mut spaces);
                body.push_str("<text:tab/>");
            }
            '\n' => {
                flush(&mut body, &mut spaces);
                body.push_str("<text:line-break/>");
            }
            '\r' => {}
            c => {
                if spaces > 0 {
                    body.push(' ');
                    spaces -= 1;
                    flush(&mut body, &mut spaces);
                }
                body.push_str(&esc(&c.to_string()));
            }
        }
        first_char = false;
    }
    if spaces > 0 {
        body.push(' ');
        spaces -= 1;
        flush(&mut body, &mut spaces);
    }
    body
}

/// Rich text runs (`cell.runs`) as `<text:p><text:span ...>...</text:span></text:p>`, emitting
/// deduplicated `style:family="text"` automatic styles into `auto` (ODF-S5).
fn rich_text_xml(
    runs: &[ibis_doc_model::CellRun],
    link: Option<&str>,
    auto: &mut String,
    text_style_ids: &mut HashMap<String, String>,
) -> String {
    let mut body = String::new();
    for run in runs {
        let mut props = String::new();
        if run.bold == Some(true) {
            props.push_str(" fo:font-weight=\"bold\"");
        } else if run.bold == Some(false) {
            props.push_str(" fo:font-weight=\"normal\"");
        }
        if run.italic == Some(true) {
            props.push_str(" fo:font-style=\"italic\"");
        } else if run.italic == Some(false) {
            props.push_str(" fo:font-style=\"normal\"");
        }
        match run.underline {
            Some(CellUnderline::Double | CellUnderline::DoubleAccounting) => props.push_str(" style:text-underline-style=\"solid\" style:text-underline-type=\"double\""),
            Some(CellUnderline::None) => props.push_str(" style:text-underline-style=\"none\""),
            Some(_) => props.push_str(" style:text-underline-style=\"solid\" style:text-underline-type=\"single\""),
            None => {}
        }
        if run.strike == Some(true) {
            props.push_str(" style:text-line-through-style=\"solid\"");
        } else if run.strike == Some(false) {
            props.push_str(" style:text-line-through-style=\"none\"");
        }
        if let Some(c) = run.color {
            props.push_str(&format!(" fo:color=\"#{:06X}\"", c.0));
        }
        if let Some(sz) = run.size {
            props.push_str(&format!(" fo:font-size=\"{}pt\"", sz as f64 / 100.0));
        }
        if let Some(f) = &run.font {
            props.push_str(&format!(" style:font-name=\"{0}\" fo:font-family=\"{0}\"", esc(f)));
        }
        let seg = inline_text_xml(&run.text);
        if props.is_empty() {
            body.push_str(&seg);
        } else {
            let next_id = text_style_ids.len() + 1;
            let sname = text_style_ids.entry(props.clone()).or_insert_with(|| {
                let id = format!("T{next_id}");
                auto.push_str(&format!("<style:style style:name=\"{id}\" style:family=\"text\"><style:text-properties{props}/></style:style>"));
                id
            });
            body.push_str(&format!("<text:span text:style-name=\"{sname}\">{seg}</text:span>"));
        }
    }
    match link {
        Some(l) => format!("<text:p><text:a xlink:href=\"{}\">{body}</text:a></text:p>", esc(l)),
        None => format!("<text:p>{body}</text:p>"),
    }
}

/// Convert an Excel header/footer code string (`&L...&C...&R...`, `&P`, `&N`, `&A`, `&F`, `&D`, `&T`, `&&`)
/// into ODF `<style:header>` or `<style:footer>` XML with `<style:region-left/center/right>` (ODF-S5).
fn header_footer_xml(tag: &str, code: Option<&str>) -> String {
    let Some(code) = code.filter(|s| !s.is_empty()) else {
        return format!("<style:{tag} style:display=\"false\"/>");
    };
    let (mut left, mut center, mut right) = (String::new(), String::new(), String::new());
    let mut cur = 1u8; // 0 = left, 1 = center, 2 = right
    let chars: Vec<char> = code.chars().collect();
    let mut i = 0;
    let push_to = |which: u8, s: &str, l: &mut String, c: &mut String, r: &mut String| match which {
        0 => l.push_str(s),
        2 => r.push_str(s),
        _ => c.push_str(s),
    };
    while i < chars.len() {
        if chars[i] == '&' && i + 1 < chars.len() {
            let n = chars[i + 1];
            match n {
                'L' | 'l' => {
                    cur = 0;
                    i += 2;
                    continue;
                }
                'C' | 'c' => {
                    cur = 1;
                    i += 2;
                    continue;
                }
                'R' | 'r' => {
                    cur = 2;
                    i += 2;
                    continue;
                }
                'P' | 'p' => {
                    push_to(cur, "\u{2}P", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                'N' | 'n' => {
                    push_to(cur, "\u{2}N", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                'A' | 'a' => {
                    push_to(cur, "\u{2}A", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                'F' | 'f' => {
                    push_to(cur, "\u{2}F", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                'D' | 'd' => {
                    push_to(cur, "\u{2}D", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                'T' | 't' => {
                    push_to(cur, "\u{2}T", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                '&' => {
                    push_to(cur, "&", &mut left, &mut center, &mut right);
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        let s = chars[i].to_string();
        push_to(cur, &s, &mut left, &mut center, &mut right);
        i += 1;
    }
    let render_region = |raw: &str| -> String {
        raw.split('\n')
            .map(|line| {
                let mut out = String::from("<text:p>");
                let mut it = line.chars();
                while let Some(ch) = it.next() {
                    if ch == '\u{2}' {
                        match it.next() {
                            Some('P') => out.push_str("<text:page-number>1</text:page-number>"),
                            Some('N') => out.push_str("<text:page-count>1</text:page-count>"),
                            Some('A') => out.push_str("<text:sheet-name/>"),
                            Some('F') => out.push_str("<text:file-name/>"),
                            Some('D') => out.push_str("<text:date/>"),
                            Some('T') => out.push_str("<text:time/>"),
                            _ => {}
                        }
                    } else {
                        out.push_str(&esc(&ch.to_string()));
                    }
                }
                out.push_str("</text:p>");
                out
            })
            .collect()
    };
    let mut inner = String::new();
    if !left.is_empty() {
        inner.push_str(&format!("<style:region-left>{}</style:region-left>", render_region(&left)));
    }
    if !center.is_empty() {
        inner.push_str(&format!("<style:region-center>{}</style:region-center>", render_region(&center)));
    }
    if !right.is_empty() {
        inner.push_str(&format!("<style:region-right>{}</style:region-right>", render_region(&right)));
    }
    if inner.is_empty() {
        format!("<style:{tag} style:display=\"false\"/>")
    } else {
        format!("<style:{tag}>{inner}</style:{tag}>")
    }
}

/// Build `<style:page-layout>` and `<style:master-page>` for sheet `si` (ODF-S5).
fn page_layout_and_master(si: usize, sheet: &Sheet) -> (String, String) {
    let p = &sheet.print;
    let (short_w, long_h) = (p.paper.0.min(p.paper.1), p.paper.0.max(p.paper.1));
    let (pw, ph) = if p.landscape { (long_h, short_w) } else { (short_w, long_h) };
    let mut props = format!(
        " fo:page-width=\"{}\" fo:page-height=\"{}\" style:print-orientation=\"{}\" fo:margin-left=\"{}\" fo:margin-right=\"{}\" fo:margin-top=\"{}\" fo:margin-bottom=\"{}\"",
        cm(pw),
        cm(ph),
        if p.landscape { "landscape" } else { "portrait" },
        cm(p.margins[0]),
        cm(p.margins[1]),
        cm(p.margins[2]),
        cm(p.margins[3]),
    );
    if let Some((fw, fh)) = p.fit_to {
        props.push_str(&format!(" style:scale-to-X=\"{fw}\" style:scale-to-Y=\"{fh}\""));
    } else if p.scale > 0 {
        props.push_str(&format!(" style:scale-to=\"{}%\"", p.scale));
    }
    match p.centered {
        (true, true) => props.push_str(" style:table-centering=\"both\""),
        (true, false) => props.push_str(" style:table-centering=\"horizontal\""),
        (false, true) => props.push_str(" style:table-centering=\"vertical\""),
        (false, false) => {}
    }
    let mut print_tokens = vec!["charts", "objects", "drawings"];
    if p.grid_lines {
        print_tokens.push("grid");
    }
    if p.headings {
        print_tokens.push("headers");
    }
    props.push_str(&format!(" style:print=\"{}\"", print_tokens.join(" ")));
    if p.over_then_down {
        props.push_str(" style:print-page-order=\"ltr\"");
    }
    if p.use_first_page_number
        && let Some(first) = p.first_page_number
        && first > 0
    {
        props.push_str(&format!(" style:first-page-number=\"{first}\""));
    }
    let layout = format!("<style:page-layout style:name=\"pm{si}\"><style:page-layout-properties{props}/><style:header-style/><style:footer-style/></style:page-layout>");
    let hdr = header_footer_xml("header", p.header_footer.odd_header.as_deref());
    let ftr = header_footer_xml("footer", p.header_footer.odd_footer.as_deref());
    let master = format!("<style:master-page style:name=\"mp{si}\" style:page-layout-name=\"pm{si}\">{hdr}{ftr}</style:master-page>");
    (layout, master)
}

/// Infer workbook cell references for a chart's series when explicit `ChartRefs` are unavailable
/// (e.g. `write_ods(&presentation)` without a source package), so Excel 365 renders linked charts (ODF-S6).
fn infer_chart_refs(sheets: &[(String, bool, std::sync::Arc<Sheet>)], chart: &ibis_doc_model::Chart) -> Option<Vec<ibis_formats::SeriesRefs>> {
    let mut all_series: Vec<(&ibis_doc_model::Series, bool)> = Vec::new();
    for g in &chart.groups {
        let is_scatter = matches!(g.kind, ibis_doc_model::ChartType::Scatter { .. });
        for s in &g.series {
            all_series.push((s, is_scatter));
        }
    }
    if all_series.is_empty() {
        return None;
    }
    let cell_num = |c: &ibis_doc_model::SheetCell| match &c.value {
        CellValue::Number(v) => Some(*v),
        _ => None,
    };
    let cell_str = |c: &ibis_doc_model::SheetCell| match &c.value {
        CellValue::Text(t) => t.clone(),
        _ => c.text.clone(),
    };
    let sheet_ref_excel = |name: &str| -> String {
        if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            name.to_string()
        } else {
            format!("'{}'", name.replace('\'', "''"))
        }
    };
    // Build cell lookup maps once per sheet (capped at 65,536 cells) instead of per series.
    let sheet_maps: Vec<Option<(HashMap<(u32, u32), &ibis_doc_model::SheetCell>, u32)>> = sheets
        .iter()
        .map(|(_, _, sheet)| {
            if sheet.cells.len() > 65_536 {
                return None;
            }
            let mut max_col = 0u32;
            let mut map = HashMap::new();
            for c in &sheet.cells {
                max_col = max_col.max(c.column);
                map.insert((c.row, c.column), c);
            }
            Some((map, max_col))
        })
        .collect();
    // limit-ok: bounded by chart.groups series already in memory
    let mut out = Vec::with_capacity(all_series.len());
    let mut any_linked = false;
    for (s, is_scatter) in all_series {
        let n = s.values.len();
        let Some((first_idx, first_val)) = s.values.iter().enumerate().find_map(|(i, v)| v.map(|x| (i, x.0))) else {
            out.push(ibis_formats::SeriesRefs::default());
            continue;
        };
        let mut best: Option<(bool, String, u32, u32, u32, usize)> = None; // (name_matched, sheet, r0, r1, col, sheet_idx)
        for (si, (sname, _, sheet)) in sheets.iter().enumerate() {
            let Some((map, _)) = sheet_maps[si].as_ref() else { continue };
            for cell in &sheet.cells {
                let Some(v) = cell_num(cell) else { continue };
                if (v - first_val).abs() > 1e-6 || cell.row < first_idx as u32 {
                    continue;
                }
                let r0 = cell.row - first_idx as u32;
                let col = cell.column;
                let matched = (0..n).all(|k| {
                    let want = s.values[k].map(|x| x.0);
                    let got = map.get(&(r0 + k as u32, col)).and_then(|c| cell_num(c));
                    match (want, got) {
                        (Some(w), Some(g)) => (w - g).abs() <= 1e-6,
                        (None, None) => true,
                        _ => false,
                    }
                });
                if !matched {
                    continue;
                }
                let name_matched = !s.name.is_empty()
                    && r0 > 0
                    && map.get(&(r0 - 1, col)).is_some_and(|c| cell_str(c) == s.name);
                if best.as_ref().is_none_or(|b| !b.0 && name_matched) {
                    best = Some((name_matched, sname.clone(), r0, r0 + n as u32 - 1, col, si));
                    if name_matched {
                        break;
                    }
                }
            }
            if best.as_ref().is_some_and(|b| b.0) {
                break;
            }
        }
        if let Some((name_matched, sname, r0, r1, col, si)) = best {
            let qsheet = sheet_ref_excel(&sname);
            let col_l = column_letters(col);
            let values_ref = format!("{qsheet}!${col_l}${}:${col_l}${}", r0 + 1, r1 + 1);
            let name_ref = name_matched.then(|| format!("{qsheet}!${col_l}${}", r0));
            let Some((map, max_col)) = sheet_maps[si].as_ref() else {
                out.push(ibis_formats::SeriesRefs::default());
                continue;
            };
            let max_col = *max_col;
            let cat_ref = if is_scatter && s.x_values.len() == n && s.x_values.iter().any(Option::is_some) {
                (0..=max_col)
                    .filter(|&cc| cc != col)
                    .find(|&cc| {
                        (0..n).all(|k| match (s.x_values[k].map(|x| x.0), map.get(&(r0 + k as u32, cc)).and_then(|c| cell_num(c))) {
                            (Some(w), Some(g)) => (w - g).abs() <= 1e-6,
                            (None, None) => true,
                            _ => false,
                        })
                    })
                    .map(|cc| {
                        let cl = column_letters(cc);
                        format!("{qsheet}!${cl}${}:${cl}${}", r0 + 1, r1 + 1)
                    })
            } else if !is_scatter && s.categories.len() == n && s.categories.iter().any(|c| !c.is_empty()) {
                (0..=max_col)
                    .filter(|&cc| cc != col)
                    .find(|&cc| {
                        (0..n).all(|k| {
                            let got = map.get(&(r0 + k as u32, cc)).map(|c| cell_str(c)).unwrap_or_default();
                            got == s.categories[k]
                        })
                    })
                    .map(|cc| {
                        let cl = column_letters(cc);
                        format!("{qsheet}!${cl}${}:${cl}${}", r0 + 1, r1 + 1)
                    })
            } else {
                None
            };
            any_linked = true;
            out.push(ibis_formats::SeriesRefs {
                name: name_ref,
                categories: cat_ref,
                values: Some(values_ref),
                sizes: None,
            });
        } else {
            out.push(ibis_formats::SeriesRefs::default());
        }
    }
    any_linked.then_some(out)
}

/// Format an Excel `_xlnm.Print_Titles` formula (`Sheet1!$1:$2`, `'S'!$A:$A,'S'!$2:$4`) as an ODF
/// `<table:named-expression table:name="Print_Titles" .../>` expression (`of:=['S'.$A:.$A]~['S'.$2:.$4]`, ODF-S5).
fn print_titles_odf_expression(formula: &str) -> Option<String> {
    let mut parts = Vec::new();
    for raw in formula.split(',') {
        let part = raw.trim();
        let (sheet, range) = part.rsplit_once('!')?;
        let sheet_name = ibis_calc::formula::unquote_sheet(sheet);
        let qsheet = if !sheet_name.is_empty() && sheet_name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            format!("'{sheet_name}'")
        } else {
            format!("'{}'", sheet_name.replace('\'', "''"))
        };
        let range = range.trim();
        let odf_range = match range.split_once(':') {
            Some((a, b)) => format!("[{qsheet}.{a}:.{b}]"),
            None => format!("[{qsheet}.{range}]"),
        };
        parts.push(odf_range);
    }
    (!parts.is_empty()).then(|| format!("of:={}", parts.join("~")))
}

/// Whether `text`, what is before the last `!` of a reference, is the name of one sheet: quoted, or of the letters a name has without quotes (`[1]Sheet1` is of another workbook). `Sheet1!$A$1,Sheet1` of
/// two references is not (K0422).
fn is_one_sheet(text: &str) -> bool {
    match text.strip_prefix('\'') {
        Some(rest) => rest.strip_suffix('\'').is_some_and(|name| !name.replace("''", "").contains('\'')),
        None => text.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '[' | ']')),
    }
}

/// Emit `<table:named-range>` for a pure single-sheet cell/range reference, or `<table:named-expression>`
/// for constants, formulas, 3D references, and full-row/col references (ODF-S3).
fn named_item_xml(n: &ibis_doc_model::DefinedName, default_sheet: &str, sheet_names: &[String]) -> String {
    let f = n.formula.trim();
    if let Some((sheet, range)) = f.rsplit_once('!')
        && !sheet.contains(':')
        && is_one_sheet(sheet)
    {
        let sheet_clean = ibis_calc::formula::unquote_sheet(sheet);
        let cells: Vec<&str> = range.trim().split(':').collect();
        if !cells.is_empty()
            && cells.len() <= 2
            && cells.iter().all(|c| cell_at(&c.chars().collect::<Vec<_>>(), 0) == Some(c.len()))
        {
            let address = if cells.len() == 2 {
                format!("{0}.{1}:{0}.{2}", sheet_part(&sheet_clean), cells[0], cells[1])
            } else {
                format!("{0}.{1}", sheet_part(&sheet_clean), cells[0])
            };
            // (With its `$`, K0422. A part without one is, in Excel's file, as it is seen from A1.)
            return format!(
                "<table:named-range table:name=\"{}\" table:base-cell-address=\"{}.$A$1\" table:cell-range-address=\"{}\"/>",
                esc(&n.name),
                sheet_part(&sheet_clean),
                address
            );
        }
    }
    let expr = formula_to_odf_with_sheets(f, sheet_names);
    format!(
        "<table:named-expression table:name=\"{}\" table:base-cell-address=\"{}.A1\" table:expression=\"{}\"/>",
        esc(&n.name),
        sheet_part(default_sheet),
        esc(&expr)
    )
}

/// Build `settings.xml` containing `ooo:view-settings` frozen pane configuration for all sheets that
/// have `sheet.frozen` set (ODF-S5).
fn settings_xml_for(sheets: &[(String, bool, std::sync::Arc<Sheet>)]) -> Option<String> {
    let mut table_entries = String::new();
    for (name, _, sheet) in sheets {
        let Some((cols, rows)) = sheet.frozen.filter(|&(c, r)| c > 0 || r > 0) else { continue };
        let h_mode = if cols > 0 { 2 } else { 0 };
        let v_mode = if rows > 0 { 2 } else { 0 };
        table_entries.push_str(&format!(
            "<config:config-item-map-entry config:name=\"{}\"><config:config-item config:name=\"HorizontalSplitMode\" config:type=\"short\">{h_mode}</config:config-item><config:config-item config:name=\"VerticalSplitMode\" config:type=\"short\">{v_mode}</config:config-item><config:config-item config:name=\"HorizontalSplitPosition\" config:type=\"int\">{cols}</config:config-item><config:config-item config:name=\"VerticalSplitPosition\" config:type=\"int\">{rows}</config:config-item><config:config-item config:name=\"PositionRight\" config:type=\"int\">{cols}</config:config-item><config:config-item config:name=\"PositionBottom\" config:type=\"int\">{rows}</config:config-item></config:config-item-map-entry>",
            esc(name)
        ));
    }
    if table_entries.is_empty() {
        return None;
    }
    Some(format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-settings xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:ooo=\"http://openoffice.org/2004/office\" office:version=\"1.3\"><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item-map-named config:name=\"Tables\">{table_entries}</config:config-item-map-named></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>"
    ))
}

/// The extent of `sizes` (a size for each of the first indexes, `default` after) up to `at`: the index there and the offset in it.
fn locate(sizes: &[i64], default: i64, at: i64, limit: u32) -> (u32, i64) {
    let (mut index, mut start) = (0u32, 0i64);
    loop {
        let size = sizes.get(index as usize).copied().unwrap_or(default);
        if at < start + size {
            return (index, (at - start).max(0));
        }
        start += size;
        index += 1;
        if index >= limit {
            return (limit - 1, 0);
        }
    }
}

/// The pictures on a sheet's slide as frames anchored in the cell they start in: by (row, column), the XML of each.
/// The images are collected into `files` (path in the package, media type, bytes).
#[allow(clippy::too_many_arguments)]
fn pictures_of(
    presentation: &Presentation,
    sheets: &[(String, bool, std::sync::Arc<Sheet>)],
    si: usize,
    refs: ChartRefs,
    slide: &ibis_doc_model::Slide,
    sheet: &Sheet,
    name: &str,
    files: &mut Vec<(String, String, std::sync::Arc<[u8]>)>,
    objects: &mut Vec<(String, String)>,
    shape_styles: &mut String,
) -> BTreeMap<(u32, u32), Vec<String>> {
    use ibis_doc_model::{MediaFormat, ShapeKind};
    let mut out: BTreeMap<(u32, u32), Vec<String>> = BTreeMap::new();
    let end_sheet = sheet_addr_name(name);
    let shape_prefix = format!("gs{si}_");
    for (n, shape) in slide.shapes.iter().enumerate() {
        if let ShapeKind::Chart(c) = &shape.kind {
            let series_refs = refs(shape.id, c).or_else(|| infer_chart_refs(sheets, c));
            let Some((xml, linked)) = chart::content(c, shape.frame.width, shape.frame.height, series_refs.as_deref()) else { continue };
            let notify = if linked.is_empty() { String::new() } else { format!(" draw:notify-on-update-of-ranges=\"{}\"", linked.join(" ")) };
            let dir = format!("Object {}", objects.len() + 1);
            objects.push((dir.clone(), xml));
            let f = shape.frame;
            let (c0, x0) = locate(&sheet.columns, sheet.default_column, f.x, 16384);
            let (r0, y0) = locate(&sheet.rows, sheet.default_row, f.y, 1_048_576);
            let (c1, x1) = locate(&sheet.columns, sheet.default_column, f.x + f.width, 16384);
            let (r1, y1) = locate(&sheet.rows, sheet.default_row, f.y + f.height, 1_048_576);
            out.entry((r0, c0)).or_default().push(format!(
                "<draw:frame draw:z-index=\"{n}\" draw:name=\"Chart {}\" draw:style-name=\"gr1\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" table:end-cell-address=\"{}.{}\" table:end-x=\"{}\" table:end-y=\"{}\"><draw:object{notify} xlink:href=\"./{dir}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>",
                objects.len(),
                cm(f.width),
                cm(f.height),
                cm(x0),
                cm(y0),
                esc(&end_sheet),
                format!("{}{}", column_letters(c1), r1 + 1),
                cm(x1),
                cm(y1)
            ));
            continue;
        }
        if matches!(shape.kind, ShapeKind::Auto(_) | ShapeKind::TextBox(_) | ShapeKind::Line(_)) {
            let f = shape.frame;
            let (c0, x0) = locate(&sheet.columns, sheet.default_column, f.x, 16384);
            let (r0, y0) = locate(&sheet.rows, sheet.default_row, f.y, 1_048_576);
            let (c1, x1) = locate(&sheet.columns, sheet.default_column, f.x + f.width, 16384);
            let (r1, y1) = locate(&sheet.rows, sheet.default_row, f.y + f.height, 1_048_576);
            let end_addr = format!("{end_sheet}.{}{}", column_letters(c1), r1 + 1);
            if let Some(xml) = shapes::shape_xml(shape, &shape_prefix, n, x0, y0, (&end_addr, x1, y1), shape_styles) {
                out.entry((r0, c0)).or_default().push(xml);
            }
            continue;
        }
        let ShapeKind::Picture(picture) = &shape.kind else { continue };
        let Some(media) = presentation.media.iter().find(|m| m.id == picture.media) else { continue };
        let (ext, mime) = match media.format {
            MediaFormat::Png => ("png", "image/png"),
            MediaFormat::Jpeg => ("jpg", "image/jpeg"),
            MediaFormat::Gif => ("gif", "image/gif"),
            MediaFormat::Bmp => ("bmp", "image/bmp"),
            MediaFormat::Tiff => ("tif", "image/tiff"),
            MediaFormat::Webp => ("webp", "image/webp"),
            MediaFormat::Svg => ("svg", "image/svg+xml"),
            MediaFormat::Emf => ("emf", "image/x-emf"),
            MediaFormat::Wmf => ("wmf", "image/x-wmf"),
            _ => continue,
        };
        let path = match files.iter().find(|(_, _, d)| std::sync::Arc::ptr_eq(d, &media.data) || **d == *media.data) {
            Some((p, ..)) => p.clone(),
            None => {
                let p = format!("Pictures/image{}.{ext}", files.len() + 1);
                files.push((p.clone(), mime.to_string(), media.data.clone()));
                p
            }
        };
        let f = shape.frame;
        let (c0, x0) = locate(&sheet.columns, sheet.default_column, f.x, 16384);
        let (r0, y0) = locate(&sheet.rows, sheet.default_row, f.y, 1_048_576);
        let (c1, x1) = locate(&sheet.columns, sheet.default_column, f.x + f.width, 16384);
        let (r1, y1) = locate(&sheet.rows, sheet.default_row, f.y + f.height, 1_048_576);
        let end = format!("{end_sheet}.{}{}", column_letters(c1), r1 + 1);
        let title = if picture.name.is_empty() { format!("Picture {}", n + 1) } else { picture.name.clone() };
        // A translucent picture has a style of its own with its `draw:image-opacity` (GitHub issue #365); the others share `gr1`.
        let opacity = crate::odp_style::image_opacity_attr(picture.effects.opacity);
        let style = if opacity.is_empty() {
            "gr1".to_string()
        } else {
            let style = format!("gi{}", shape_styles.len());
            shape_styles.push_str(&format!("<style:style style:name=\"{style}\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"{opacity}/></style:style>"));
            style
        };
        let descr = if picture.alt_text.description.is_empty() { String::new() } else { format!("<svg:desc>{}</svg:desc>", esc(&picture.alt_text.description)) };
        out.entry((r0, c0)).or_default().push(format!(
            "<draw:frame draw:z-index=\"{n}\" draw:name=\"{}\" draw:style-name=\"{style}\" svg:width=\"{}\" svg:height=\"{}\" svg:x=\"{}\" svg:y=\"{}\" table:end-cell-address=\"{}\" table:end-x=\"{}\" table:end-y=\"{}\"><draw:image xlink:href=\"{path}\" xlink:type=\"simple\" xlink:show=\"embed\" xlink:actuate=\"onLoad\"/>{descr}</draw:frame>",
            esc(&title),
            cm(f.width),
            cm(f.height),
            cm(x0),
            cm(y0),
            esc(&end),
            cm(x1),
            cm(y1)
        ));
    }
    out
}

/// Where the series of a sheet's chart (shape, chart as read) take their data from: references into the workbook.
pub(crate) type ChartRefs<'a> = &'a dyn Fn(ibis_doc_model::ShapeId, &ibis_doc_model::Chart) -> Option<Vec<ibis_formats::SeriesRefs>>;

/// The workbook of `presentation` as an `.ods`.
pub fn write(presentation: &Presentation) -> Result<Vec<u8>, Error> {
    write_with(presentation, &|_, _| None)
}

/// The workbook of `presentation` as an `.ods`, its charts' series reading the cells `refs` names (as they do in the
/// `.xlsx` they came from) beside the data they hold themselves.
pub(crate) fn write_with(presentation: &Presentation, refs: ChartRefs) -> Result<Vec<u8>, Error> {
    let workbook = presentation.workbook.as_ref().ok_or_else(|| Error::new("ブックではありません"))?;
    let mut sheets: Vec<(String, bool, std::sync::Arc<Sheet>)> = Vec::new();
    let mut sheet_slides: Vec<Option<ibis_doc_model::SlideId>> = Vec::new();
    for ws in &workbook.sheets {
        let sheet = match ws.slide {
            Some(id) => presentation.slides.iter().find(|s| s.id == id).and_then(sheet_of_slide).cloned(),
            None => ws.hidden.clone(),
        };
        if let Some(sheet) = sheet {
            sheets.push((ws.name.clone(), ws.state != SheetState::Visible, sheet));
            sheet_slides.push(ws.slide);
        }
    }
    if sheets.is_empty() {
        return Err(Error::new("シートがありません"));
    }
    let sheet_names: Vec<String> = sheets.iter().map(|(n, ..)| n.clone()).collect();
    let mut data_styles: Vec<String> = Vec::new();
    let mut data_names: HashMap<String, (String, Kind)> = HashMap::new();
    let mut auto = String::new();
    let mut page_layouts = String::new();
    let mut master_pages = String::new();
    let mut body = String::new();
    let mut column_styles: HashMap<(i64, bool, bool), String> = HashMap::new();
    let mut row_styles: HashMap<(i64, bool, bool), String> = HashMap::new();
    let mut text_style_ids: HashMap<String, String> = HashMap::new();
    // The pictures' files (`Pictures/imageN.ext`, once for each medium).
    let mut named_styles = String::new();
    let mut all_validations = String::new();
    let mut next_style = 0u32;
    let mut chart_objects: Vec<(String, String)> = Vec::new();
    let mut picture_files: Vec<(String, String, std::sync::Arc<[u8]>)> = Vec::new();
    for (si, (name, hidden, sheet)) in sheets.iter().enumerate() {
        let (pl_xml, mp_xml) = page_layout_and_master(si, sheet);
        page_layouts.push_str(&pl_xml);
        master_pages.push_str(&mp_xml);
        auto.push_str(&format!(
            "<style:style style:name=\"ta{si}\" style:family=\"table\" style:master-page-name=\"mp{si}\"><style:table-properties table:display=\"{}\"/></style:style>",
            !*hidden
        ));
        let slide = sheet_slides[si].and_then(|id| presentation.slides.iter().find(|s| s.id == id));
        let max_shape_col = slide
            .map(|slide| {
                slide
                    .shapes
                    .iter()
                    .filter(|s| !matches!(s.kind, ibis_doc_model::ShapeKind::Sheet(_)))
                    .map(|s| locate(&sheet.columns, sheet.default_column, s.frame.x + s.frame.width, 16384).0 as usize + 1)
                    .max()
                    .unwrap_or(0)
            })
            .unwrap_or(0);
        let mut frames = slide.map(|slide| pictures_of(presentation, &sheets, si, refs, slide, sheet, name, &mut picture_files, &mut chart_objects, &mut auto)).unwrap_or_default();
        for c in &sheet.comments {
            let lines: String = c.text.split('\n').map(|l| format!("<text:p>{}</text:p>", esc(l))).collect();
            frames.entry((c.row, c.column)).or_default().insert(0, format!("<office:annotation><dc:creator>{}</dc:creator>{lines}</office:annotation>", esc(&c.author)));
        }
        let mut validation_cells: HashMap<(u32, u32), String> = HashMap::new();
        let validation_xml = features::validations(sheet, name, &format!("val{si}_"), &mut validation_cells);
        let mut cf_style_maps: HashMap<(u32, u32), Vec<(String, String, String)>> = HashMap::new();
        let cond_xml = features::conditional(sheet, name, &mut next_style, &mut named_styles, &mut cf_style_maps);
        let mut frame_rows: BTreeSet<u32> = frames.keys().map(|(r, _)| *r).collect();
        frame_rows.extend(validation_cells.keys().map(|(r, _)| *r));
        all_validations.push_str(&validation_xml);
        let mut cell_style_names: HashMap<u32, String> = HashMap::new();
        let mut cell_style_bodies: HashMap<u32, (String, String)> = HashMap::new(); // style_idx -> (data_ref, inner_xml)
        // Styles used (cells + column default styles, ODF-S5).
        let mut used: BTreeSet<u32> = sheet.cells.iter().map(|c| c.style).collect();
        for &(_, _, cs) in sheet.column_styles.iter() {
            used.insert(cs);
        }
        for &u in &used {
            let Some(st) = sheet.styles.get(u as usize) else { continue };
            let mut data_ref = String::new();
            if let Some(entry) = data_names.get(&st.number_format) {
                data_ref = format!(" style:data-style-name=\"{}\"", entry.0);
            } else {
                let n = format!("N{}", data_styles.len() + 1);
                if let Some((xml, kind)) = data_style_named(&st.number_format, &n) {
                    data_styles.push(xml);
                    data_ref = format!(" style:data-style-name=\"{n}\"");
                    data_names.insert(st.number_format.clone(), (n, kind));
                }
            }
            let sname = format!("ce{si}_{u}");
            let mut text = String::new();
            if st.bold {
                text.push_str(" fo:font-weight=\"bold\"");
            }
            if st.italic {
                text.push_str(" fo:font-style=\"italic\"");
            }
            match st.underline {
                CellUnderline::None => {}
                CellUnderline::Double | CellUnderline::DoubleAccounting => text.push_str(" style:text-underline-style=\"solid\" style:text-underline-type=\"double\""),
                _ => text.push_str(" style:text-underline-style=\"solid\" style:text-underline-type=\"single\""),
            }
            if st.strike {
                text.push_str(" style:text-line-through-style=\"solid\"");
            }
            if st.color.0 != 0 {
                text.push_str(&format!(" fo:color=\"#{:06X}\"", st.color.0));
            }
            text.push_str(&format!(" fo:font-size=\"{}pt\"", st.font_size as f64 / 100.0));
            if let Some(f) = &st.font {
                text.push_str(&format!(" style:font-name=\"{0}\" fo:font-family=\"{0}\"", esc(f)));
            }
            let mut cell = String::new();
            if let Some(f) = st.fill {
                cell.push_str(&format!(" fo:background-color=\"#{:06X}\"", f.0));
            }
            for (n, b) in [("left", &st.left), ("right", &st.right), ("top", &st.top), ("bottom", &st.bottom)] {
                if b.is_some() {
                    cell.push_str(&format!(" fo:border-{n}=\"{}\"", border_text(b)));
                }
            }
            if st.vertical_set || st.vertical != CellVerticalAlign::Bottom {
                cell.push_str(match st.vertical {
                    CellVerticalAlign::Top => " style:vertical-align=\"top\"",
                    CellVerticalAlign::Center => " style:vertical-align=\"middle\"",
                    _ => " style:vertical-align=\"bottom\"",
                });
            }
            if st.wrap {
                cell.push_str(" fo:wrap-option=\"wrap\"");
            }
            if st.shrink {
                cell.push_str(" style:shrink-to-fit=\"true\"");
            }
            match st.reading_order {
                ibis_doc_model::ReadingOrder::Context => {}
                ibis_doc_model::ReadingOrder::LeftToRight => cell.push_str(" style:writing-mode=\"lr-tb\""),
                ibis_doc_model::ReadingOrder::RightToLeft => cell.push_str(" style:writing-mode=\"rl-tb\""),
            }
            if st.rotation == 255 {
                cell.push_str(" style:direction=\"ttb\"");
            } else if st.rotation != 0 {
                let angle = if st.rotation <= 90 { st.rotation as i32 } else { 360 - (st.rotation as i32 - 90) };
                cell.push_str(&format!(" style:rotation-angle=\"{angle}\""));
            }
            let mut para = String::new();
            match st.align {
                CellAlign::Left => para.push_str(" fo:text-align=\"start\""),
                CellAlign::Center | CellAlign::CenterAcross => para.push_str(" fo:text-align=\"center\""),
                CellAlign::Right => para.push_str(" fo:text-align=\"end\""),
                CellAlign::Justify | CellAlign::Distributed => para.push_str(" fo:text-align=\"justify\""),
                _ => {}
            }
            if st.indent > 0 {
                para.push_str(&format!(" fo:margin-left=\"{}pt\"", st.indent * 9));
            }
            let mut inner = format!("<style:table-cell-properties{cell}/>");
            if !para.is_empty() {
                inner.push_str(&format!("<style:paragraph-properties{para}/>"));
            }
            inner.push_str(&format!("<style:text-properties{text}/>"));
            auto.push_str(&format!("<style:style style:name=\"{sname}\" style:family=\"table-cell\" style:parent-style-name=\"Default\"{data_ref}>{inner}</style:style>"));
            cell_style_names.insert(u, sname);
            cell_style_bodies.insert(u, (data_ref, inner));
        }
        // Deduplicated cell-style variants carrying ODF 1.3 `<style:map>` conditional formats for Excel 365 (ODF-S4).
        let mut mapped_style_cache: HashMap<(u32, Vec<(String, String, String)>), String> = HashMap::new();
        let col_breaks: BTreeSet<u32> = sheet.print.column_breaks.iter().copied().collect();
        let row_breaks: BTreeSet<u32> = sheet.print.row_breaks.iter().copied().collect();
        let col_default_of = |col: u32| -> Option<u32> {
            sheet.column_styles.iter().find(|&&(a, b, _)| a <= col && col <= b).map(|&(_, _, s)| s)
        };
        let print_ranges_attr = sheet.print_area.map(|pa| {
            let sn = sheet_addr_name(name);
            format!(
                " table:print-ranges=\"{}.{}:{}.{}\"",
                esc(&sn),
                format!("{}{}", column_letters(pa.first_column), pa.first_row + 1),
                esc(&sn),
                format!("{}{}", column_letters(pa.last_column), pa.last_row + 1),
            )
        }).unwrap_or_default();
        // Columns and rows.
        let mut table = format!(
            "<table:table table:name=\"{}\" table:style-name=\"ta{si}\"{print_ranges_attr}{}>",
            esc(name),
            if *hidden { " table:display=\"false\"" } else { "" }
        );
        let max_col_style = sheet.column_styles.iter().map(|&(_, b, _)| b as usize + 1).max().unwrap_or(0);
        let max_col_break = col_breaks.iter().next_back().map(|&b| b as usize + 1).unwrap_or(0);
        let ncols = sheet.columns.len().max(max_shape_col).max(max_col_style).max(max_col_break).clamp(1, 16384);
        let mut c = 0;
        while c < ncols {
            let w = sheet.columns.get(c).copied().unwrap_or(sheet.default_column);
            let brk = col_breaks.contains(&(c as u32));
            let def_s = col_default_of(c as u32);
            let mut e = c + 1;
            while !brk
                && e < ncols
                && sheet.columns.get(e).copied().unwrap_or(sheet.default_column) == w
                && !col_breaks.contains(&(e as u32))
                && col_default_of(e as u32) == def_s
            {
                e += 1;
            }
            let hide = w == 0;
            let real = if hide { sheet.hidden_columns.get(&(c as u32)).copied().unwrap_or(sheet.default_column) } else { w };
            let key = (real, hide, brk);
            let len = column_styles.len();
            let style = column_styles.entry(key).or_insert_with(|| {
                let n = format!("co{}", len + 1);
                let brk_attr = if brk { " fo:break-before=\"page\"" } else { "" };
                auto.push_str(&format!("<style:style style:name=\"{n}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{}\"{brk_attr}/></style:style>", cm(real)));
                n
            });
            let def_attr = def_s
                .and_then(|u| cell_style_names.get(&u))
                .map(|sn| format!(" table:default-cell-style-name=\"{sn}\""))
                .unwrap_or_default();
            table.push_str(&format!(
                "<table:table-column table:style-name=\"{style}\" table:number-columns-repeated=\"{}\"{def_attr}{}/>",
                e - c,
                if hide { " table:visibility=\"collapse\"" } else { "" }
            ));
            c = e;
        }
        // Cells by row.
        let mut by_row: BTreeMap<u32, Vec<&ibis_doc_model::SheetCell>> = BTreeMap::new();
        for cell in &sheet.cells {
            by_row.entry(cell.row).or_default().push(cell);
        }
        // The cells that have something besides a value: shapes, notes, validations.
        let placed: BTreeSet<(u32, u32)> = frames.keys().chain(validation_cells.keys()).copied().collect();
        let mut merges = merge_rows::MergeRows::new(&sheet.merges);
        let mut links: HashMap<(u32, u32), String> = HashMap::new();
        for h in &sheet.hyperlinks {
            let target = match (&h.target, &h.location) {
                (Some(t), _) => Some(t.clone()),
                (None, Some(l)) => Some(format!("#{}", l.replace('!', "."))),
                _ => None,
            };
            if let Some(t) = target {
                links.entry((h.range.first_row, h.range.first_column)).or_insert(t);
            }
        }
        let last_row = by_row
            .keys()
            .next_back()
            .copied()
            .into_iter()
            .chain(sheet.merges.iter().map(|m| m.last_row))
            .chain(frame_rows.iter().next_back().copied())
            .chain(row_breaks.iter().next_back().copied())
            .chain(sheet.rows.iter().rposition(|r| *r != sheet.default_row).map(|r| r as u32))
            .max();
        // The height of a row, whether it is hidden, and whether the height is one the person set. Another row is as high as what is in it: `use-optimal-row-height`,
        // with which Excel fits it on opening (`false` cuts off text that wraps, #249 T03). A sheet whose standard height is a set one has it in its other rows.
        let set_default = sheet.default_row_rule.0 == ibis_doc_model::DefaultRowRule::CustomHeight;
        let height_of = |row: u32| {
            let height = sheet.rows.get(row as usize).copied().unwrap_or(sheet.default_row);
            let hide = height == 0;
            let real = if hide { sheet.hidden_rows.get(&row).copied().unwrap_or(sheet.default_row) } else { height };
            (real, hide, sheet.custom_rows.contains(&row) || (set_default && real == sheet.default_row))
        };
        if let Some(last_row) = last_row {
            let mut row = 0u32;
            while row <= last_row {
                merges.go_to(row);
                let (real, hide, fixed) = height_of(row);
                let r_brk = row_breaks.contains(&row);
                let cells = by_row.get(&row).map(Vec::as_slice).unwrap_or_default();
                // Rows with nothing of their own, the same height and the same covered cells are written once.
                let mut e = row + 1;
                if cells.is_empty() && !frame_rows.contains(&row) && !r_brk {
                    let mut until = merges.alike_until(row).min(last_row + 1);
                    if merges.covers(row) {
                        until = until.min(row + COVERED_ROWS);
                    }
                    while e < until && !row_breaks.contains(&e) && !by_row.contains_key(&e) && !frame_rows.contains(&e) && height_of(e) == (real, hide, fixed) {
                        e += 1;
                    }
                }
                let len = row_styles.len();
                let style = row_styles.entry((real, r_brk, fixed)).or_insert_with(|| {
                    let n = format!("ro{}", len + 1);
                    let brk_attr = if r_brk { " fo:break-before=\"page\"" } else { "" };
                    auto.push_str(&format!("<style:style style:name=\"{n}\" style:family=\"table-row\"><style:table-row-properties style:row-height=\"{}\" style:use-optimal-row-height=\"{}\"{brk_attr}/></style:style>", cm(real), !fixed));
                    n
                });
                let repeated = if e > row + 1 { format!(" table:number-rows-repeated=\"{}\"", e - row) } else { String::new() };
                table.push_str(&format!("<table:table-row table:style-name=\"{style}\"{repeated}{}>", if hide { " table:visibility=\"collapse\"" } else { "" }));
                let by_col: HashMap<u32, &&ibis_doc_model::SheetCell> = cells.iter().map(|c| (c.column, c)).collect();
                let columns = cells.iter().map(|c| c.column).chain(placed.range((row, 0)..=(row, u32::MAX)).map(|(_, c)| *c));
                let pieces = merges.pieces(row, columns);
                if pieces.is_empty() {
                    table.push_str("<table:table-cell/>");
                }
                let mut next = 0u32;
                for piece in pieces {
                    let col = piece.column;
                    if col > next {
                        table.push_str(&format!("<table:table-cell table:number-columns-repeated=\"{}\"/>", col - next));
                    }
                    next = col + piece.count;
                    if piece.covered {
                        let mut left = piece.count;
                        while left > 0 {
                            let count = left.min(COVERED_COLUMNS);
                            let repeated = if count > 1 { format!(" table:number-columns-repeated=\"{count}\"") } else { String::new() };
                            table.push_str(&format!("<table:covered-table-cell{repeated}/>"));
                            left -= count;
                        }
                        continue;
                    }
                    let span = merges.span(row, col).map(|(r, c)| format!(" table:number-rows-spanned=\"{r}\" table:number-columns-spanned=\"{c}\"")).unwrap_or_default();
                    let shapes = frames.get(&(row, col)).map(|f| f.concat()).unwrap_or_default();
                    let span = format!("{span}{}", validation_cells.get(&(row, col)).map(|v| format!(" table:content-validation-name=\"{v}\"")).unwrap_or_default());
                    let Some(cell) = by_col.get(&col) else {
                        if shapes.is_empty() {
                            table.push_str(&format!("<table:table-cell{span}/>"));
                        } else {
                            table.push_str(&format!("<table:table-cell{span}>{shapes}</table:table-cell>"));
                        }
                        continue;
                    };
                    let st = sheet.styles.get(cell.style as usize);
                    let kind = st.and_then(|s| data_names.get(&s.number_format)).map(|d| d.1);
                    let style = if let Some(maps) = cf_style_maps.get(&(row, col)) {
                        let (data_ref, inner) = cell_style_bodies.get(&cell.style).map(|(d, i)| (d.as_str(), i.as_str())).unwrap_or(("", ""));
                        let next_m = mapped_style_cache.len() + 1;
                        let sname = mapped_style_cache.entry((cell.style, maps.clone())).or_insert_with(|| {
                            let id = format!("ce{si}_{}_m{next_m}", cell.style);
                            let maps_xml: String = maps
                                .iter()
                                .map(|(cond, apply, base)| format!("<style:map style:condition=\"of:{}\" style:apply-style-name=\"{apply}\" style:base-cell-address=\"{}\"/>", esc(cond), esc(base)))
                                .collect();
                            auto.push_str(&format!("<style:style style:name=\"{id}\" style:family=\"table-cell\" style:parent-style-name=\"Default\"{data_ref}>{inner}{maps_xml}</style:style>"));
                            id
                        });
                        format!(" table:style-name=\"{sname}\"")
                    } else {
                        cell_style_names.get(&cell.style).map(|n| format!(" table:style-name=\"{n}\"")).unwrap_or_default()
                    };
                    let matrix_attr = if cell.formula.is_some()
                        && let Some(spill) = sheet.spills.get(&(row, col))
                    {
                        let mr = spill.last_row.saturating_sub(spill.first_row) + 1;
                        let mc = spill.last_column.saturating_sub(spill.first_column) + 1;
                        format!(" table:number-matrix-columns-spanned=\"{mc}\" table:number-matrix-rows-spanned=\"{mr}\"")
                    } else {
                        String::new()
                    };
                    let formula = cell.formula.as_deref().map(|f| format!(" table:formula=\"{}\"", esc(&formula_to_odf_with_sheets(f, &sheet_names)))).unwrap_or_default();
                    let link = links.get(&(row, col)).map(String::as_str);
                    let (value_attrs, shown) = match (&cell.value, cell.kind) {
                        (CellValue::Number(n), _) => {
                            let n = *n;
                            match kind {
                                Some(Kind::Date) => {
                                    let serial = n + if workbook.date1904 { 1462.0 } else { 0.0 };
                                    let day = serial.floor();
                                    let (y, m, d) = ibis_calc::eval::convert::civil_from_days(day as i64 - 25569);
                                    let secs = ((serial - day) * 86400.0).round() as u32;
                                    let date = format!("{y:04}-{m:02}-{d:02}");
                                    let v = if secs > 0 { format!("{date}T{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60) } else { date };
                                    (format!(" office:value-type=\"date\" office:date-value=\"{v}\""), cell.text.clone())
                                }
                                Some(Kind::Time) => {
                                    let secs = (n * 86400.0).round() as i64;
                                    (format!(" office:value-type=\"time\" office:time-value=\"PT{:02}H{:02}M{:02}S\"", secs / 3600, secs / 60 % 60, secs % 60), cell.text.clone())
                                }
                                Some(Kind::Percent) => (format!(" office:value-type=\"percentage\" office:value=\"{}\"", ibis_calc::number_to_xml(n)), cell.text.clone()),
                                Some(Kind::Currency) => (format!(" office:value-type=\"currency\" office:value=\"{}\"", ibis_calc::number_to_xml(n)), cell.text.clone()),
                                _ => (format!(" office:value-type=\"float\" office:value=\"{}\"", ibis_calc::number_to_xml(n)), cell.text.clone()),
                            }
                        }
                        (CellValue::Bool(b), _) => (format!(" office:value-type=\"boolean\" office:boolean-value=\"{b}\""), if *b { "TRUE".into() } else { "FALSE".into() }),
                        (CellValue::Text(t), _) => (" office:value-type=\"string\"".to_string(), t.clone()),
                        (CellValue::Error(_), _) => (" office:value-type=\"string\"".to_string(), cell.text.clone()),
                        (CellValue::Empty, CellKind::Empty) => (String::new(), String::new()),
                        (CellValue::Empty, _) => (String::new(), String::new()),
                    };
                    if shown.is_empty() && value_attrs.is_empty() && formula.is_empty() && shapes.is_empty() {
                        table.push_str(&format!("<table:table-cell{style}{span}/>"));
                    } else if shown.is_empty() && value_attrs.is_empty() && formula.is_empty() {
                        table.push_str(&format!("<table:table-cell{style}{span}>{shapes}</table:table-cell>"));
                    } else {
                        let p_xml = if cell.formula.is_none()
                            && let Some(runs) = cell.runs.as_deref()
                            && !runs.is_empty()
                        {
                            rich_text_xml(runs, link, &mut auto, &mut text_style_ids)
                        } else {
                            text_xml(&shown, link)
                        };
                        table.push_str(&format!("<table:table-cell{style}{span}{matrix_attr}{formula}{value_attrs}>{shapes}{p_xml}</table:table-cell>"));
                    }
                }
                table.push_str("</table:table-row>");
                row = e;
            }
        } else {
            table.push_str("<table:table-row><table:table-cell/></table:table-row>");
        }
        // Sheet-scoped named expressions (`Print_Titles` + local names, ODF-S3/S5).
        let mut sheet_names_xml = String::new();
        for n in &workbook.names {
            if n.sheet != Some(si) {
                continue;
            }
            if n.name.eq_ignore_ascii_case("_xlnm.Print_Titles") {
                if let Some(expr) = print_titles_odf_expression(&n.formula) {
                    sheet_names_xml.push_str(&format!(
                        "<table:named-expression table:name=\"Print_Titles\" table:base-cell-address=\"{}.A1\" table:expression=\"{}\"/>",
                        sheet_part(name),
                        esc(&expr)
                    ));
                }
                continue;
            }
            if n.hidden || n.name.eq_ignore_ascii_case("_xlnm.Print_Area") {
                continue;
            }
            sheet_names_xml.push_str(&named_item_xml(n, name, &sheet_names));
        }
        if !sheet_names_xml.is_empty() {
            table.push_str(&format!("<table:named-expressions>{sheet_names_xml}</table:named-expressions>"));
        }
        table.push_str(&cond_xml);
        table.push_str("</table:table>");
        body.push_str(&table);
    }
    // Workbook-scoped named ranges & general named expressions (ODF-S3).
    let mut names = String::new();
    let default_sheet = sheet_names.first().map(String::as_str).unwrap_or("Sheet1");
    for n in &workbook.names {
        if n.hidden || n.sheet.is_some() || n.name.starts_with("_xlnm.") {
            continue;
        }
        names.push_str(&named_item_xml(n, default_sheet, &sheet_names));
    }
    if !names.is_empty() {
        body.push_str(&format!("<table:named-expressions>{names}</table:named-expressions>"));
    }
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:calcext=\"urn:org:documentfoundation:names:experimental:calc:xmlns:calcext:1.0\" xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"";
    let validations = if all_validations.is_empty() { String::new() } else { format!("<table:content-validations>{all_validations}</table:content-validations>") };
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-content {ns} office:version=\"1.3\"><office:automatic-styles>{}{auto}<style:style style:name=\"gr1\" style:family=\"graphic\"><style:graphic-properties draw:stroke=\"none\" draw:fill=\"none\"/></style:style></office:automatic-styles><office:body><office:spreadsheet>{validations}{body}</office:spreadsheet></office:body></office:document-content>",
        data_styles.concat()
    );
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<office:document-styles {ns} office:version=\"1.3\"><office:styles><style:default-style style:family=\"table-cell\"><style:text-properties style:font-name=\"Arial\" fo:font-size=\"10pt\"/></style:default-style><style:style style:name=\"Default\" style:family=\"table-cell\"/><style:style style:name=\"standard\" style:family=\"graphic\"/>{named_styles}</office:styles><office:automatic-styles>{page_layouts}</office:automatic-styles><office:master-styles>{master_pages}</office:master-styles></office:document-styles>"
    );
    let settings = settings_xml_for(&sheets);
    let settings_entry = if settings.is_some() {
        "<manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/>"
    } else {
        ""
    };
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>{SETTINGS}{PICTURES}</manifest:manifest>";
    let mut zip = ibis_ooxml::zip::Writer::new();
    let meta = ibis_ooxml::zip::EntryMeta::default();
    let mut put = |name: &str, data: &str| zip.add(name, meta, data.as_bytes()).map_err(|e| Error::new(format!("{e}")));
    // The `mimetype` first and not compressed is what the specification asks; the writer stores small entries as they are.
    put("mimetype", "application/vnd.oasis.opendocument.spreadsheet")?;
    let object_entries: String = chart_objects.iter().map(|(dir, _)| format!("<manifest:file-entry manifest:full-path=\"{dir}/\" manifest:media-type=\"application/vnd.oasis.opendocument.chart\"/><manifest:file-entry manifest:full-path=\"{dir}/content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"{dir}/styles.xml\" manifest:media-type=\"text/xml\"/>")).collect();
    let entries: String = object_entries + &picture_files.iter().map(|(path, mime, _)| format!("<manifest:file-entry manifest:full-path=\"{path}\" manifest:media-type=\"{mime}\"/>")).collect::<String>();
    put("META-INF/manifest.xml", &manifest.replace("{SETTINGS}", settings_entry).replace("{PICTURES}", &entries))?;
    put("content.xml", &content)?;
    put("styles.xml", &styles)?;
    if let Some(settings_xml) = &settings {
        put("settings.xml", settings_xml)?;
    }
    for (dir, xml) in &chart_objects {
        put(&format!("{dir}/content.xml"), xml)?;
        put(&format!("{dir}/styles.xml"), chart::STYLES)?;
    }
    for (path, _, data) in &picture_files {
        zip.add(path, meta, data).map_err(|e| Error::new(format!("{e}")))?;
    }
    zip.finish().map_err(|e| Error::new(format!("{e}")))
}

/// What a workbook has that `write` (`.ods`) does not keep, as keys (`xlsx.ods-unkept.<key>`), for the save-loss confirmation (K0173 R3).
pub(crate) fn unkept(presentation: &Presentation) -> Vec<&'static str> {
    let mut keys = Vec::new();
    let mut sparklines = false;
    let mut pivot_tables = false;
    for slide in &presentation.slides {
        if let Some(sheet) = sheet_of_slide(slide) {
            if !sparklines && !sheet.sparklines.is_empty() {
                sparklines = true;
            }
            if !pivot_tables && !sheet.pivots.is_empty() {
                pivot_tables = true;
            }
        }
    }
    if sparklines {
        keys.push("sparklines");
    }
    if pivot_tables {
        keys.push("pivot-tables");
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formulas_become_open_formula() {
        assert_eq!(formula_to_odf("SUM(A1:A3,2)"), "of:=SUM([.A1:.A3];2)");
        assert_eq!(formula_to_odf("B2*Sheet2!C3+1"), "of:=[.B2]*[$Sheet2.C3]+1");
        assert_eq!(formula_to_odf("IF(A1>0,\"a,b\",\"c\")"), "of:=IF([.A1]>0;\"a,b\";\"c\")");
        assert_eq!(formula_to_odf("SUM('My Sheet'!A1:B2)"), "of:=SUM([$'My Sheet'.A1:.B2])");
        assert_eq!(formula_to_odf("LOG10($A$1)"), "of:=LOG10([.$A$1])");
        assert_eq!(formula_to_odf("SUM(Data!A2:Data!A6)+SUM(A2:Data!A6)"), "of:=SUM([$Data.A2]:[$Data.A6])+SUM([.A2]:[$Data.A6])");
        assert_eq!(formula_to_odf("LEN(@A1:A3)"), "of:=LEN(COM.MICROSOFT.SINGLE([.A1:.A3]))");
        assert_eq!(formula_to_odf("@A1:A3*2"), "of:=COM.MICROSOFT.SINGLE([.A1:.A3])*2");
        assert_eq!(formula_to_odf("SUM(Sheet1:Sheet3!A1)"), "of:=SUM([$Sheet1.A1:$Sheet3.A1])");
        assert_eq!(formula_to_odf("SUM(A:A)"), "of:=SUM([.A:.A])");
        assert_eq!(formula_to_odf("SUM(1:3)"), "of:=SUM([.1:.3])");
        assert_eq!(formula_to_odf("SUM({1,2;3,4})"), "of:=SUM({1;2|3;4})");
        assert_eq!(formula_to_odf("Data!A1,Data!B2:C3"), "of:=[$Data.A1]~[$Data.B2:.C3]");
        assert_eq!(formula_to_odf("AREAS((A1,B2))+SUM((A1+1),2)"), "of:=AREAS(([.A1]~[.B2]))+SUM(([.A1]+1);2)");
        assert_eq!(formula_to_odf("LAMBDA(x,y,x+y)(1,2)"), "of:=LAMBDA(x;y;x+y)(1;2)");
        assert_eq!(formula_to_odf("'Q1:Q2'!A1+1"), "of:=[$'Q1:Q2'.A1]+1");
        assert_eq!(column_letters(27), "AB");
    }

    #[test]
    fn number_formats_become_data_styles() {
        let (xml, kind) = data_style("#,##0.00").unwrap();
        assert!(kind == Kind::Number && xml.contains("decimal-places=\"2\"") && xml.contains("grouping=\"true\""), "{xml}");
        assert!(data_style("0.0%").unwrap().1 == Kind::Percent);
        let (xml, kind) = data_style("$#,##0.00").unwrap();
        assert!(kind == Kind::Currency && xml.contains("<number:currency-style") && xml.contains("<number:currency-symbol>$</number:currency-symbol>"), "{xml}");
        let (xml, kind) = data_style("0.00E+00").unwrap();
        assert!(kind == Kind::Scientific && xml.contains("<number:scientific-number") && xml.contains("min-exponent-digits=\"2\""), "{xml}");
        let (xml, kind) = data_style("#,##0;(#,##0);\"-\"").unwrap();
        assert!(kind == Kind::Number && xml.contains("style:condition=\"value()&gt;0\"") && xml.contains("style:condition=\"value()&lt;0\""), "{xml}");
        let (xml, kind) = data_style("yyyy/mm/dd").unwrap();
        assert!(kind == Kind::Date && xml.contains("<number:year number:style=\"long\"/>") && xml.contains("<number:month number:style=\"long\"/>"), "{xml}");
        let (xml, kind) = data_style("h:mm:ss").unwrap();
        assert!(kind == Kind::Time && xml.contains("<number:minutes number:style=\"long\"/>"), "{xml}");
        let (xml, kind) = data_style("[h]:mm:ss").unwrap();
        assert!(kind == Kind::Time && xml.contains("number:truncate-on-overflow=\"false\""), "{xml}");
        assert!(data_style("General").is_none());
    }
}
