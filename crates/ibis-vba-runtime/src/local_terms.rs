// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The `*Local` properties of a range (`NumberFormatLocal`, `FormulaLocal`, `FormulaR1C1Local`; GitHub issue #252 R3): the number format and
//! the formula in the terms of the system's region, as Excel takes them from Windows' regional settings (not from its own language: a Japanese
//! Excel in the United States region answers `General`). The region's terms come from the system (`Host::system_worksheet_international`).

use ibis_vba::HostError;

/// The terms of the system's region that the `*Local` properties use.
#[derive(Clone, Debug)]
pub(crate) struct Region {
    /// `xlListSeparator`: what separates a function's arguments in `FormulaLocal`.
    pub list: char,
    /// `xlDecimalSeparator`.
    pub decimal: char,
    /// `xlCountrySetting`: the country code of the system's region (81 Japan).
    pub country: i32,
}

/// The name a region gives General (`NumberFormatLocal` of a cell of General): Japan's 「G/標準」, else `General`.
fn general_name(region: &Region) -> &'static str {
    if region.country == 81 { "G/標準" } else { "General" }
}

/// `NumberFormatLocal`: the cell's number format in the region's terms.
pub(crate) fn number_format_local(code: &str, region: &Region) -> String {
    if code.eq_ignore_ascii_case("general") {
        return general_name(region).to_owned();
    }
    code.to_owned()
}

/// The number format a `NumberFormatLocal` written in the region's terms is. A word that is not a format's (Excel in the United States region
/// given 「G/標準」 or 「標準」) is kept as text, each character quoted as Excel stores it (`g/"標""準"`, `"標""準"`; Excel's answers): the
/// characters of the format codes stay, `G` taken as the era's `g`.
pub(crate) fn number_format_from_local(text: &str, region: &Region) -> String {
    if text.eq_ignore_ascii_case(general_name(region)) || text.eq_ignore_ascii_case("general") {
        return "General".to_owned();
    }
    let mut out = String::with_capacity(text.len()); // limit-ok: sized by the text already held, not by a number read from a file
    let mut quoted = false;
    for c in text.chars() {
        if quoted {
            out.push(c);
            quoted = c != '"';
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            'G' => out.push('g'),
            c if c.is_ascii() => out.push(c),
            c => {
                out.push('"');
                out.push(c);
                out.push('"');
            }
        }
    }
    out
}

/// The formula a `FormulaLocal` written in the region's terms is: the region's list separator between arguments, its decimal separator in
/// numbers. A separator that is not the region's (`;` between arguments where the list separator is `,`) is error 1004, as Excel answers.
pub(crate) fn formula_from_local(text: &str, region: &Region) -> Result<String, HostError> {
    let refuse = || HostError::new(1004, "Application-defined or object-defined error");
    let mut out = String::with_capacity(text.len()); // limit-ok: sized by the text already held, not by a number read from a file
    let mut quoted = false;
    let mut braces = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    out.push(chars.next().unwrap_or('"'));
                } else {
                    quoted = false;
                }
            }
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '{' => {
                braces += 1;
                out.push(c);
            }
            '}' => {
                braces = braces.saturating_sub(1);
                out.push(c);
            }
            // An array constant keeps its own separators (`{1,2;3,4}`).
            _ if braces > 0 => out.push(c),
            // The decimal separator of a number (a digit each side: `STDEV.S` keeps its point).
            c if c == region.decimal && out.ends_with(|p: char| p.is_ascii_digit()) && chars.peek().is_some_and(char::is_ascii_digit) => out.push('.'),
            c if c == region.list => out.push(','),
            ';' | ',' => return Err(refuse()),
            c => out.push(c),
        }
    }
    Ok(out)
}

/// `FormulaLocal` of a formula: in the region's terms.
pub(crate) fn formula_local(formula: &str, region: &Region) -> String {
    if region.list == ',' && region.decimal == '.' {
        return formula.to_owned();
    }
    let mut out = String::with_capacity(formula.len()); // limit-ok: sized by the text already held, not by a number read from a file
    let mut quoted = false;
    let mut braces = 0usize;
    let mut chars = formula.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            out.push(c);
            quoted = c != '"';
            continue;
        }
        match c {
            '"' => {
                quoted = true;
                out.push(c);
            }
            '{' => {
                braces += 1;
                out.push(c);
            }
            '}' => {
                braces = braces.saturating_sub(1);
                out.push(c);
            }
            _ if braces > 0 => out.push(c),
            ',' => out.push(region.list),
            '.' if out.ends_with(|p: char| p.is_ascii_digit()) && chars.peek().is_some_and(char::is_ascii_digit) => out.push(region.decimal),
            c => out.push(c),
        }
    }
    out
}

/// A formula of A1 references in R1C1, for the cell at `row`, `column` (0-based): a relative row or column as its distance (`R[-1]`, `C[2]`),
/// an absolute one as its number (`R1`, `C3`), the same row or column as nothing (`RC[-1]`). Text in quotes and the names of functions stay.
/// (The same rule as the sheet's clipboard writes in SpreadsheetML, `ibis-office-xlsx` `clipboard_xmlss::a1_to_r1c1`.)
pub(crate) fn a1_to_r1c1(formula: &str, row: u32, column: u32) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let q = c;
            out.push(c);
            i += 1;
            while i < chars.len() {
                out.push(chars[i]);
                if chars[i] == q {
                    if chars.get(i + 1) == Some(&q) {
                        out.push(q);
                        i += 2;
                        continue;
                    }
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }
        let word_before = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '.');
        if (c == '$' || c.is_ascii_uppercase()) && !word_before {
            let mut j = i;
            let col_abs = chars.get(j) == Some(&'$');
            if col_abs {
                j += 1;
            }
            let ls = j;
            while j < chars.len() && chars[j].is_ascii_uppercase() && j - ls < 3 {
                j += 1;
            }
            let letters: String = chars[ls..j].iter().collect();
            let row_abs = chars.get(j) == Some(&'$');
            let mut k = if row_abs { j + 1 } else { j };
            let ds = k;
            while k < chars.len() && chars[k].is_ascii_digit() {
                k += 1;
            }
            let digits: String = chars[ds..k].iter().collect();
            let after_ok = chars.get(k).is_none_or(|n| !(n.is_alphanumeric() || *n == '_' || *n == '(' || *n == '!' || *n == '.'));
            if !letters.is_empty()
                && !digits.is_empty()
                && after_ok
                && let (Some(col), Ok(r)) = (column_index(&letters), digits.parse::<u32>())
                && r >= 1
            {
                let r = r - 1;
                let rpart = if row_abs { format!("R{}", r + 1) } else if r == row { "R".to_string() } else { format!("R[{}]", i64::from(r) - i64::from(row)) };
                let cpart = if col_abs { format!("C{}", col + 1) } else if col == column { "C".to_string() } else { format!("C[{}]", i64::from(col) - i64::from(column)) };
                out.push_str(&rpart);
                out.push_str(&cpart);
                i = k;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn column_index(letters: &str) -> Option<u32> {
    let mut n: u32 = 0;
    for c in letters.chars() {
        n = n.checked_mul(26)?.checked_add(c as u32 - 'A' as u32 + 1)?;
    }
    (1..=16_384).contains(&n).then(|| n - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn us() -> Region {
        Region { list: ',', decimal: '.', country: 1 }
    }

    #[test]
    fn number_formats_in_the_united_states_region() {
        assert_eq!(number_format_local("General", &us()), "General");
        assert_eq!(number_format_from_local("G/標準", &us()), "g/\"標\"\"準\"");
        assert_eq!(number_format_from_local("標準", &us()), "\"標\"\"準\"");
        assert_eq!(number_format_from_local("#,##0.00", &us()), "#,##0.00");
        assert_eq!(number_format_from_local("yyyy/m/d", &us()), "yyyy/m/d");
    }

    #[test]
    fn formulas_in_the_united_states_region() {
        assert_eq!(formula_from_local("=SUM(1.5,2)", &us()).unwrap(), "=SUM(1.5,2)");
        assert_eq!(formula_from_local("=SUM(1.5;2)", &us()).unwrap_err().number, 1004);
        assert_eq!(formula_from_local("={1,2;3,4}", &us()).unwrap(), "={1,2;3,4}");
        assert_eq!(a1_to_r1c1("=IF(A1>0,\"yes\",\"no\")", 2, 2), "=IF(R[-2]C[-2]>0,\"yes\",\"no\")");
    }

    #[test]
    fn formulas_where_the_decimal_is_a_comma() {
        let de = Region { list: ';', decimal: ',', country: 49 };
        assert_eq!(formula_local("=STDEV.S(1.5,2)", &de), "=STDEV.S(1,5;2)");
        assert_eq!(formula_from_local("=STDEV.S(1,5;2)", &de).unwrap(), "=STDEV.S(1.5,2)");
    }
}
