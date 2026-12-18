// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! A number in a field of the UI (a font size, a length, a zoom, an angle; GitHub issue #454): ONE place that writes it with the decimal separator of the
//! region setting (`region::current`, as Word, Excel and PowerPoint do: the region's, not the UI language's) and reads what a person types.
//!
//! * [`shown`]: the text of a number made with `.` (a `format!`) as the field shows it (`10.5` is `10,5` in de-DE).
//! * [`TypedNumber::parse_typed`]: the number typed. In a region whose decimal separator is `,` both `10,5` and `10.5` (the number pad) are 10.5. In one whose
//!   decimal separator is `.` the `,` is the separator of groups: `1,000` is 1000, and `10,5` is no number, so the value before stays (never 105, 10 or 10.5;
//!   decided 2026-12-16). The full-width digits of a Japanese IME are read too (#406 V5).
//!
//! The cells of a sheet have their own reading (`region::read_number`, K0039), and a value of a file is never read or written with this.
//! `tests/issue454_rule.rs` of the app looks for a field that goes around it.

use std::str::FromStr;

/// What was typed is not a number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NotNumber;

/// The text of a number written with `.` as the fields show it: with the region's decimal separator. A text without one (a whole number, an empty text) is
/// itself; what follows the number (a mixed size `10.5+`) stays.
pub fn shown(text: impl Into<String>) -> String {
    let text = text.into();
    match crate::region::current().decimal {
        '.' => text,
        decimal => text.replace('.', &decimal.to_string()),
    }
}

/// The words of the UI that name numbers (`2.25 pt`, `between 0.01 and 1584 pt`) with the region's decimal separator: the translations write them as the
/// language does, which is not the region's (English UI in Poland). Only a number with one separator that can be a fraction is changed: `1,000` (groups of three
/// digits), `1,3,5-8` (a list), `1.4.11` (a version) and `0028,0301` (a tag) stay. `i18n::text` gives every text of the tables to this.
pub fn message(text: &str) -> std::borrow::Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut places = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b',')) {
            i += 1;
        }
        let run = text[start..i].trim_end_matches(['.', ',']);
        if let Some((whole, fraction)) = run.split_once(['.', ',']) {
            let groups = whole != "0" && whole.len() <= 3 && fraction.len() == 3;
            let tag = whole.len() > 1 && whole.starts_with('0');
            if !groups && !tag && fraction.bytes().all(|b| b.is_ascii_digit()) {
                places.push(start + whole.len());
            }
        }
    }
    if places.is_empty() {
        return text.into();
    }
    let decimal = crate::region::current().decimal.to_string();
    let mut out = text.to_owned();
    // From the end, so that the places before stay where they are.
    for place in places.into_iter().rev() {
        out.replace_range(place..place + 1, &decimal);
    }
    out.into()
}

/// A character of a number typed with a Japanese IME as the half-width one.
fn half_width_char(c: char) -> char {
    match c {
        '０'..='９' => char::from_u32(c as u32 - '０' as u32 + '0' as u32).unwrap_or(c),
        '．' => '.',
        '，' => ',',
        '－' | '−' => '-',
        '＋' => '+',
        '％' => '%',
        _ => c,
    }
}

/// `typed` with half-width digits and signs and `.` as the decimal separator, trimmed (what follows the number, such as a unit, is kept). In a region whose
/// decimal separator is `.`, the `,` of a number with proper groups (`1,234.5`) goes, and any other `,` stays: the text is no number then.
pub fn half_width(typed: &str) -> String {
    let decimal = crate::region::current().decimal;
    let text: String = typed.trim().chars().map(half_width_char).map(|c| if c == '٫' || c == decimal { '.' } else { c }).collect();
    if decimal != '.' {
        return text.replace(',', ".");
    }
    let end = number_end(&text);
    if grouped(&text[..end], ',', '.') { text[..end].replace(',', "") + &text[end..] } else { text }
}

/// Where the number at the start of a text of [`half_width`] ends: a sign, digits and both separators, so that a number with a separator in the wrong place is
/// never read as the part before it (`10,5 pt` in en-US is no number, not 10).
pub fn number_end(text: &str) -> usize {
    text.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || matches!(c, '.' | ',') || (i == 0 && matches!(c, '-' | '+')))).map_or(text.len(), |(i, _)| i)
}

/// Whether `typed` starts with digits that are not a number (`10,5` in en-US, `10,,5`, `10.5.2`): a wrong number, not a word or an empty field.
pub fn is_broken(typed: &str) -> bool {
    let text = half_width(typed);
    let number = &text[..number_end(&text)];
    number.bytes().any(|b| b.is_ascii_digit()) && number.parse::<f64>().is_err()
}

/// A text of [`shown`] made while the decimal separator was `from`, with the separator of the region now.
pub fn reshown(text: &str, from: char) -> String {
    text.replace(from, &crate::region::current().decimal.to_string())
}

/// Whether `number` has groups of three digits: `1,234,567.8` (the first group is not 0: `0,123` is a fraction written in another region's way).
fn grouped(number: &str, thousands: char, decimal: char) -> bool {
    let digits = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let unsigned = number.strip_prefix(['-', '+']).unwrap_or(number);
    let (whole, fraction) = unsigned.split_once(decimal).unwrap_or((unsigned, ""));
    let mut groups = whole.split(thousands);
    let first = groups.next().unwrap_or_default();
    let mut rest = groups.peekable();
    (1..=3).contains(&first.len()) && !first.starts_with('0') && digits(first) && digits(fraction) && rest.peek().is_some() && rest.all(|g| g.len() == 3 && digits(g))
}

/// A text typed in a number field.
pub trait TypedNumber {
    /// The number the text is, `Err` when it is not one (`""`, `abc`, `10,,5`, `10.5.2`, `NaN`, `inf`; a fraction for a whole number type).
    fn parse_typed<T: FromStr>(&self) -> Result<T, NotNumber>;
}

impl TypedNumber for str {
    fn parse_typed<T: FromStr>(&self) -> Result<T, NotNumber> {
        let text = half_width(self);
        // `str::parse` takes `NaN` and `inf` for a number; a person does not type those as one.
        if text.chars().any(|c| c.is_alphabetic() && !matches!(c, 'e' | 'E')) {
            return Err(NotNumber);
        }
        text.parse().map_err(|_| NotNumber)
    }
}

/// The number typed in a field that also takes groups of three digits in a region whose decimal separator is `,` (an axis of a chart: `1.234,5`; where it is
/// `.`, every field takes `1,234.5`). A single separator there is the decimal one (`1.234` is 1.234: the `.` of the number pad).
pub fn parse_grouped(typed: &str) -> Result<f64, NotNumber> {
    if crate::region::current().decimal != '.' {
        let text: String = typed.trim().chars().map(half_width_char).collect();
        for (thousands, decimal) in [('.', ','), (',', '.')] {
            if grouped(&text, thousands, decimal) && (text.contains(decimal) || text.matches(thousands).count() > 1) {
                return text.replace(thousands, "").parse_typed();
            }
        }
    }
    typed.parse_typed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::region::{Region, with_region};

    fn region(name: &str) -> Region {
        Region::named(name).expect("a region of the table")
    }

    #[test]
    fn issue454_a_grouped_number_is_not_a_fraction_and_a_fraction_not_a_group() {
        with_region(region("en-US"), || {
            assert_eq!(parse_grouped(" 1,234.5 "), Ok(1234.5));
            assert_eq!(parse_grouped("1,234"), Ok(1234.0));
            assert_eq!(parse_grouped("-1,234,567"), Ok(-1234567.0));
            assert_eq!(parse_grouped("10,5"), Err(NotNumber), "never 105, 10 or 10.5");
            assert_eq!(parse_grouped("1.234"), Ok(1.234));
        });
        with_region(region("de-DE"), || {
            assert_eq!(parse_grouped("1.234,5"), Ok(1234.5));
            assert_eq!(parse_grouped("1,234"), Ok(1.234));
            assert_eq!(parse_grouped("10.5"), Ok(10.5));
            assert_eq!(parse_grouped("１０，５"), Ok(10.5));
            assert_eq!(parse_grouped("1.234.567"), Ok(1234567.0));
            for bad in ["10,,5", "10,5.2", "10.5.2", "abc", "", ",", "NaN"] {
                assert_eq!(parse_grouped(bad), Err(NotNumber), "{bad:?}");
            }
        });
    }

    #[test]
    fn issue454_a_comma_in_a_region_with_the_point_is_only_a_group() {
        for name in ["en-US", "ja-JP", "de-CH"] {
            with_region(region(name), || {
                for (typed, number) in [("1,000", 1000.0), ("1,234.5", 1234.5), ("-1,234,567", -1234567.0), ("１，０００", 1000.0), ("10.5", 10.5), ("999,999", 999999.0)] {
                    assert_eq!(typed.parse_typed::<f64>(), Ok(number), "{name} {typed}");
                    assert!(!is_broken(typed), "{name} {typed}");
                }
                for typed in ["10,5", "１０，５", "10,50", "1,0000", "1234,567", "0,123", ",123", "1,,000", "1,00", "1,000,5", "1.234,567", "10,", "1,"] {
                    assert_eq!(typed.parse_typed::<f64>(), Err(NotNumber), "{name} {typed}");
                    assert!(is_broken(typed), "{name} {typed}");
                }
                assert_eq!((half_width("1,000 pt"), half_width("10,5 pt")), ("1000 pt".into(), "10,5 pt".into()), "{name}");
            });
        }
        with_region(region("de-DE"), || {
            for typed in ["10,5", "10.5", "1,234", "10,"] {
                assert!(typed.parse_typed::<f64>().is_ok() && !is_broken(typed), "{typed}");
            }
            for typed in ["10,,5", "10,5.2", "1.234,5"] {
                assert!(is_broken(typed), "{typed}");
            }
        });
        for typed in ["", "abc", "-", ",", "auto"] {
            assert!(!is_broken(typed), "{typed}: a word or nothing");
        }
    }

    #[test]
    fn issue454_a_shown_text_moves_to_the_region_chosen() {
        with_region(region("en-US"), || assert_eq!((reshown("1,234", ','), reshown("12", ',')), ("1.234".into(), "12".into())));
        with_region(region("de-DE"), || assert_eq!((reshown("3.5", '.'), reshown("3,5", '.')), ("3,5".into(), "3,5".into())));
    }

    #[test]
    fn issue454_a_message_names_a_range_with_the_regions_separator() {
        with_region(region("de-DE"), || assert_eq!(message("Between 0.01 and 1584 pt. Then, 2."), "Between 0,01 and 1584 pt. Then, 2."));
        with_region(region("en-US"), || assert_eq!(message("zwischen 0,01 und 1584 pt"), "zwischen 0.01 und 1584 pt"));
        for name in ["de-DE", "en-US"] {
            let comma = name == "de-DE";
            with_region(region(name), || {
                for (text, changed) in [("8.5 x 14 in (-1,5pt)", if comma { "8,5 x 14 in (-1,5pt)" } else { "8.5 x 14 in (-1.5pt)" }), ("0.125", if comma { "0,125" } else { "0.125" }), ("2147483,648", if comma { "2147483,648" } else { "2147483.648" })] {
                    assert_eq!(message(text), changed);
                }
                for same in ["100,000 rows", "65.536", "1,3,5-8", "WCAG 1.4.11.", "(0028,0301)", "00:05.000", "2.", ".5", "", "é1"] {
                    assert_eq!(message(same), same);
                }
            });
        }
    }

    #[test]
    fn issue454_a_whole_number_type_takes_no_fraction() {
        assert_eq!("12".parse_typed::<u32>(), Ok(12));
        assert_eq!("１２".parse_typed::<u32>(), Ok(12));
        assert_eq!("12,5".parse_typed::<u32>(), Err(NotNumber));
        assert_eq!("1e-5".parse_typed::<f64>(), Ok(1e-5), "the solver's precision");
    }
}
