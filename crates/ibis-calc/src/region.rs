// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The regional settings that decide how text is read as a number or a date (GitHub issue K0039; design `tasks/doc/design/K0039-region-measure.md`, the measurement
//! `scripts/region/`): the decimal and thousands separators, the order of the year, month and day, the separator of the date, the currency sign.
//!
//! Excel reads what is typed into a cell, a field of a CSV file, `VALUE`, `DATEVALUE` and the like by the regional settings of the computer (Windows: HKCU\Control Panel\International).
//! A [`Region`] holds those settings and [`read_number`] / [`read_date_time`] read text by them. The values come from the system (`Region::from_settings`, filled by the app from
//! `GetLocaleInfoEx`, `NSLocale` or the `LC_*` of glibc); [`Region::named`] is the table of what Windows had when Excel was measured (`data/regions.tsv`, from
//! `scripts/gen_regions.py`), the correct answers of the tests and the values for a place that cannot read the system's (the web version).
//!
//! [`Region::legacy`] is the reading ibisOffice had before regions: `parse_number_text` and `parse_input` keep their own rules for it (a date typed as `3/4/2026` is March 4, Japanese forms
//! are read everywhere); the app asks for another region (the setting `app.region.name`).

use std::sync::{Arc, RwLock};

use crate::eval::convert::{
    current_year, days_in_month, native_digits_to_ascii, parse_time, serial_from_date, split_date_time, truncate_to_15_digits,
};
use crate::input::DateOrder;

/// Regional settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    /// The name (`ja-JP`, `de-DE`…), or `legacy`.
    pub name: String,
    /// The decimal separator.
    pub decimal: char,
    /// The thousands separator the system names (a no-break space and a narrow no-break space too: typed into a cell Excel takes the plain space).
    pub thousands: char,
    /// The digit groups, from the right: `3;0` is `[3]`, `3;2;0` is `[3, 2]` (Indian: 12,34,567).
    pub grouping: Vec<usize>,
    /// The list separator (the CSV's).
    pub list_separator: char,
    /// The order of the year, month and day of a date typed with numbers.
    pub date_order: DateOrder,
    /// The separator of the short date.
    pub date_separator: char,
    /// The currency sign.
    pub currency: String,
    /// The order of the sign and the number of a currency amount (Windows' LOCALE_ICURRENCY: 0 `$1`, 1 `1$`, 2 `$ 1`, 3 `1 $`).
    pub currency_positive: u8,
    /// The order of the sign, the number and the minus of a negative amount (Windows' LOCALE_INEGCURR, 0 `($1)` to 16 `$- 1`).
    pub currency_negative: u8,
    legacy: bool,
}

impl Region {
    /// The reading ibisOffice had before regions (the rules `parse_number_text` and `parse_input` have of their own).
    pub fn legacy() -> Self {
        Self {
            name: "legacy".into(),
            decimal: '.',
            thousands: ',',
            grouping: vec![3],
            list_separator: ',',
            date_order: DateOrder::Mdy,
            date_separator: '/',
            currency: "$".into(),
            currency_positive: 0,
            currency_negative: 1,
            legacy: true,
        }
    }

    /// Settings of the system. The order of a currency amount is the table's for a region it has (`data/regions.tsv`), else the sign
    /// before the number and the minus before both (`$1`, `-$1`); [`Region::with_currency_order`] gives the system's own.
    pub fn from_settings(name: &str, decimal: char, thousands: char, grouping: &str, list_separator: char, date_order: DateOrder, date_separator: char, currency: &str) -> Self {
        let grouping: Vec<usize> = grouping.split(';').filter_map(|g| g.trim().parse::<usize>().ok()).filter(|g| *g > 0).collect();
        Self {
            name: name.into(),
            decimal,
            thousands,
            grouping: if grouping.is_empty() { vec![3] } else { grouping },
            list_separator,
            date_order,
            date_separator,
            currency: currency.into(),
            currency_positive: currency_order_of_table(name).map_or(0, |o| o.0),
            currency_negative: currency_order_of_table(name).map_or(1, |o| o.1),
            legacy: false,
        }
    }

    /// The order of a currency amount the system says (Windows' LOCALE_ICURRENCY and LOCALE_INEGCURR; values out of their range are ignored).
    pub fn with_currency_order(mut self, positive: u8, negative: u8) -> Self {
        if positive <= 3 && negative <= 16 {
            self.currency_positive = positive;
            self.currency_negative = negative;
        }
        self
    }

    /// What Windows had for the region `name` when Excel was measured (`data/regions.tsv`), if the table has it.
    pub fn named(name: &str) -> Option<Self> {
        let table = include_str!("../data/regions.tsv");
        for line in table.lines().filter(|l| !l.starts_with('#')).skip(1) {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 8 || !f[0].eq_ignore_ascii_case(name) {
                continue;
            }
            let ch = |s: &str| unescape(s).chars().next().unwrap_or(' ');
            let order = match f[4] {
                "0" => DateOrder::Mdy,
                "1" => DateOrder::Dmy,
                _ => DateOrder::Ymd,
            };
            return Some(Self::from_settings(f[0], ch(f[1]), ch(f[2]), f[7], ch(f[3]), order, ch(f[5]), &unescape(f[6])));
        }
        None
    }

    /// The names of the regions of the table.
    pub fn names() -> Vec<String> {
        include_str!("../data/regions.tsv").lines().filter(|l| !l.starts_with('#')).skip(1).filter_map(|l| l.split('\t').next()).map(str::to_string).collect()
    }

    pub fn is_legacy(&self) -> bool {
        self.legacy
    }

    /// Whether the point separates the parts of a date (Germany, Russia, Switzerland): a date such as `3.4.2026` is read.
    fn dot_date(&self) -> bool {
        self.date_separator == '.'
    }

    /// The Japanese eras (`R8.4.3`) are read where Excel reads them (the Japanese and Thai settings).
    fn eras(&self) -> bool {
        self.name.starts_with("ja") || self.name.starts_with("th")
    }

    /// Whether the thousands separator is a kind of space (`fr`, `ru`, `sv`): Excel takes only the plain space when it is typed.
    fn space_thousands(&self) -> bool {
        self.thousands.is_whitespace()
    }

    /// The characters read as the thousands separator.
    fn thousands_chars(&self) -> Vec<char> {
        if self.space_thousands() {
            vec![' ']
        } else if self.thousands == '\u{2019}' {
            vec!['\u{2019}', '\'']
        } else {
            vec![self.thousands]
        }
    }

    /// The currency signs read before or after a number: the region's own, `$` where the point is the decimal (and in the Brazilian), the yen in both widths.
    fn currency_signs(&self) -> Vec<String> {
        let mut signs = vec![self.currency.clone()];
        if self.currency == "\u{a5}" {
            signs.push("\u{ffe5}".into());
        }
        if (self.decimal == '.' || self.currency.contains('$')) && !signs.iter().any(|s| s == "$") {
            signs.push("$".into());
        }
        signs.retain(|s| !s.is_empty());
        signs
    }
}

/// The order of a currency amount of the region `name` in the table (`currency_positive`, `currency_negative`).
fn currency_order_of_table(name: &str) -> Option<(u8, u8)> {
    include_str!("../data/regions.tsv").lines().filter(|l| !l.starts_with('#')).skip(1).find_map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        (f.len() >= 11 && f[0].eq_ignore_ascii_case(name)).then(|| Some((f[9].parse().ok()?, f[10].parse().ok()?))).flatten()
    })
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek() == Some(&'u') {
            chars.next();
            let hex: String = chars.by_ref().take(4).collect();
            if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(ch);
                continue;
            }
        }
        out.push(c);
    }
    out
}

static CURRENT: RwLock<Option<Arc<Region>>> = RwLock::new(None);

ibis_tls::thread_local! {
    /// A region this thread reads by whatever the app's is (`with_region`: the tests, which run in many threads of one process).
    static OVERRIDE: std::cell::RefCell<Option<Arc<Region>>> = const { std::cell::RefCell::new(None) };
}

/// The region the app reads by (the legacy reading until the app sets one).
pub fn current() -> Arc<Region> {
    if let Some(region) = OVERRIDE.with(|o| o.borrow().clone()) {
        return region;
    }
    if let Some(region) = CURRENT.read().ok().and_then(|g| g.clone()) {
        return region;
    }
    Arc::new(Region::legacy())
}

/// Run `f` with this thread reading by `region` (and no other thread: a test can read by a region while the rest of the tests read the legacy way).
pub fn with_region<T>(region: Region, f: impl FnOnce() -> T) -> T {
    let previous = OVERRIDE.with(|o| o.replace(Some(Arc::new(region))));
    struct Restore(Option<Arc<Region>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            OVERRIDE.with(|o| *o.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(previous);
    f()
}

/// Read by `region` from now on (the app, at its start and when the setting changes).
pub fn set_current(region: Region) {
    if let Ok(mut guard) = CURRENT.write() {
        *guard = Some(Arc::new(region));
    }
}

/// What reading a number found, for the number format Excel gives the cell.
#[derive(Clone, Debug, PartialEq)]
pub struct NumberRead {
    pub value: f64,
    /// A percent sign was there (`50%`).
    pub percent: bool,
    /// The currency sign that was there.
    pub currency: Option<String>,
    /// Thousands separators were there.
    pub grouped: bool,
    /// There was a decimal separator with digits after it.
    pub decimals: bool,
    /// There was an exponent.
    pub exponent: bool,
}

/// A number as Excel reads it from text by `region`: an optional sign (or parentheses for a negative), an optional currency sign (before or after), digits with the region's thousands separators
/// and decimal separator, an exponent, an optional percent sign. `None` if the text is not a number of the region.
pub fn read_number(text: &str, region: &Region) -> Option<NumberRead> {
    let narrowed = native_digits_to_ascii(text);
    let mut s = narrowed.trim_matches([' ', '\u{3000}']).to_string();
    let mut negative = false;
    let mut in_parentheses = false;
    if s.starts_with('(') && s.ends_with(')') && s.len() >= 2 {
        negative = true;
        in_parentheses = true;
        s = s[1..s.len() - 1].trim_matches(' ').to_string();
    }
    let mut percent = false;
    if s.ends_with('%') {
        percent = true;
        s.pop();
        s = s.trim_end_matches(' ').to_string();
    } else if s.starts_with('%') {
        percent = true;
        s.remove(0);
        s = s.trim_start_matches(' ').to_string();
    }
    if s.contains('%') {
        return None;
    }
    let mut signed = in_parentheses;
    let mut take_sign = |s: &mut String| {
        if signed {
            return;
        }
        if let Some(rest) = s.strip_prefix('-') {
            negative = !negative;
            signed = true;
            *s = rest.trim_start_matches(' ').to_string();
        } else if let Some(rest) = s.strip_prefix('+') {
            signed = true;
            *s = rest.trim_start_matches(' ').to_string();
        }
    };
    take_sign(&mut s);
    let mut currency = None;
    for sign in region.currency_signs() {
        if let Some(rest) = s.strip_prefix(sign.as_str()) {
            s = rest.trim_start_matches(' ').to_string();
            take_sign(&mut s);
            currency = Some(sign);
            break;
        }
        if let Some(rest) = s.strip_suffix(sign.as_str()) {
            s = rest.trim_end_matches(' ').to_string();
            currency = Some(sign);
            break;
        }
    }
    if s.is_empty() {
        return None;
    }
    let (mantissa, exponent) = match s.find(['e', 'E']) {
        Some(i) => (&s[..i], Some(&s[i + 1..])),
        None => (s.as_str(), None),
    };
    if let Some(e) = exponent {
        let digits = e.strip_prefix(['+', '-']).unwrap_or(e);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) || mantissa.is_empty() {
            return None;
        }
    }
    let (int_part, fraction) = match mantissa.split_once(region.decimal) {
        Some((i, f)) => (i, Some(f)),
        None => (mantissa, None),
    };
    if fraction.is_some_and(|f| f.contains(region.decimal) || !f.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let thousands = region.thousands_chars();
    let groups: Vec<&str> = int_part.split(|c| thousands.contains(&c)).collect();
    let grouped = groups.len() > 1;
    if groups.iter().any(|g| !g.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    if grouped {
        let last = groups.len() - 1;
        let two_ok = region.grouping.contains(&2);
        if groups[0].is_empty() || groups[1..].iter().enumerate().any(|(i, g)| !(g.len() >= 3 || (g.len() == 2 && two_ok && i + 1 < last))) {
            return None;
        }
    }
    let int_digits: String = groups.concat();
    let fraction_digits = fraction.unwrap_or("");
    if int_digits.is_empty() && fraction_digits.is_empty() {
        return None;
    }
    let assembled = format!("{}{}{}{}", if int_digits.is_empty() { "0" } else { &int_digits }, if fraction_digits.is_empty() { "" } else { "." }, fraction_digits, exponent.map_or(String::new(), |e| format!("e{e}")));
    let truncated = truncate_to_15_digits(&assembled);
    let mut value: f64 = truncated.parse().ok()?;
    let nonzero = int_digits.bytes().chain(fraction_digits.bytes()).any(|b| (b'1'..=b'9').contains(&b));
    if value.abs() > 9.99999999999999e307 || (value == 0.0 && nonzero) {
        return None;
    }
    if negative {
        value = -value;
    }
    if percent {
        value /= 100.0;
    }
    value.is_finite().then(|| NumberRead { value, percent, currency, grouped, decimals: fraction.is_some_and(|f| !f.is_empty()), exponent: exponent.is_some() })
}

const MONTH_NAMES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

fn month_of_name(s: &str) -> Option<u32> {
    let l = s.to_ascii_lowercase();
    let full = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    (0..12).find(|&i| l == MONTH_NAMES[i] || l == full[i]).map(|i| i as u32 + 1)
}

/// A year written with one or two digits is 1930-2029 (Excel's default cutoff).
fn century(year: i64, digits: usize) -> i64 {
    if digits <= 2 { if year < 30 { 2000 + year } else { 1900 + year } } else { year }
}

fn civil(y: i64, m: i64, d: i64, date1904: bool) -> Option<f64> {
    if !(1..=12).contains(&m) || !(1900..=9999).contains(&y) || d < 1 {
        return None;
    }
    let max_d = if !date1904 && y == 1900 && m == 2 { 29 } else { days_in_month(y, m as u32) as i64 };
    (d <= max_d).then(|| serial_from_date(y, m, d, date1904) as f64)
}

/// The serial of a date written with numbers (`3/4/2026`, `2026-3-4`, `3.4.26`, `3/4`), read in the order of `region`, or with a month's name (`3 Apr 2026`, `Apr 3, 2026`).
fn read_date_part(text: &str, region: &Region, date1904: bool) -> Option<f64> {
    let t = text.trim_matches(' ');
    // The year, month and day written with kanji (`2026年4月3日`) in the settings that put the year first; without a year (`4月3日`) in all.
    if t.contains(['年', '月', '日']) {
        if t.contains('年') && region.date_order != DateOrder::Ymd {
            return None;
        }
        return crate::eval::convert::parse_date_lenient(t, date1904, region.dot_date());
    }
    // The eras (`R8.4.3`, `令和8年4月3日`).
    let mut chars = t.chars();
    let era_letter = chars.next().is_some_and(|c| "RrHhSsTtMm".contains(c)) && chars.next().is_some_and(|c| c.is_ascii_digit());
    if era_letter || ["令和", "平成", "昭和", "大正", "明治"].iter().any(|e| t.starts_with(e)) {
        return if region.eras() { crate::eval::convert::parse_date_lenient(t, date1904, true) } else { None };
    }
    if t.chars().any(|c| c.is_alphabetic()) {
        // A month's name: `3 Apr 2026`, `Apr 3, 2026`, `3-Apr-26`, `Apr 3`, `Apr-26`, `April 2026`.
        let pieces: Vec<&str> = t.split(|c: char| [' ', '-', '/', ','].contains(&c)).filter(|p| !p.is_empty()).collect();
        let named = pieces.iter().position(|p| month_of_name(p).is_some())?;
        // Two parts, a month and a number of one or two digits: the number is the day (months first, year first), or the year where the day comes first (`Apr-26` is April 2026).
        if pieces.len() == 2 && region.date_order == DateOrder::Dmy {
            let other = pieces[1 - named];
            if other.len() <= 2 && other.bytes().all(|b| b.is_ascii_digit()) {
                let (m, y) = (month_of_name(pieces[named])? as i64, century(other.parse().ok()?, other.len()));
                return civil(y, m, 1, date1904);
            }
        }
        return crate::eval::convert::parse_date_lenient(t, date1904, false);
    }
    // Numbers only: one separator between parts.
    let seps: &[char] = if region.dot_date() { &['/', '-', '.'] } else { &['/', '-'] };
    let pieces: Vec<&str> = t.split(|c| seps.contains(&c)).collect();
    if pieces.iter().any(|p| p.is_empty() || p.len() > 4 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let n = |i: usize| pieces[i].parse::<i64>().ok();
    let year_first = pieces[0].len() >= 3;
    match pieces.len() {
        3 => {
            let (a, b, c) = (n(0)?, n(1)?, n(2)?);
            let (y, m, d, width) = if year_first {
                (a, b, c, pieces[0].len())
            } else {
                match region.date_order {
                    DateOrder::Mdy => (c, a, b, pieces[2].len()),
                    DateOrder::Dmy => (c, b, a, pieces[2].len()),
                    _ => (a, b, c, pieces[0].len()),
                }
            };
            civil(century(y, width), m, d, date1904)
        }
        2 => {
            let (a, b) = (n(0)?, n(1)?);
            let this_year = current_year();
            let month_year = |m: i64, y: i64, width: usize| if (2..=4).contains(&width) && width != 3 { civil(century(y, width), m, 1, date1904) } else { None };
            match region.date_order {
                DateOrder::Ymd => {
                    if year_first {
                        return civil(century(a, pieces[0].len()), b, 1, date1904);
                    }
                    // Month and day, else day and month, else a year of two digits and the month.
                    civil(this_year, a, b, date1904)
                        .or_else(|| civil(this_year, b, a, date1904))
                        .or_else(|| if pieces[0].len() <= 2 { civil(century(a, pieces[0].len()), b, 1, date1904) } else { None })
                }
                DateOrder::Mdy => {
                    if year_first {
                        return None;
                    }
                    civil(this_year, a, b, date1904).or_else(|| month_year(a, b, pieces[1].len()))
                }
                _ => {
                    if year_first {
                        return None;
                    }
                    civil(this_year, b, a, date1904).or_else(|| month_year(a, b, pieces[1].len()))
                }
            }
        }
        _ => None,
    }
}

/// A date, a time or both as Excel reads it by `region` (typed into a cell, a field of a CSV file, `VALUE`, `DATEVALUE`).
pub fn read_date_time(text: &str, region: &Region, date1904: bool) -> Option<f64> {
    let narrowed = native_digits_to_ascii(text);
    let t = narrowed.trim_matches([' ', '\u{3000}']);
    if t.is_empty() {
        return None;
    }
    let (date_part, time_part) = split_date_time(t);
    let time = match time_part {
        Some(tp) => Some(parse_time(tp)?),
        None => None,
    };
    let date = match date_part {
        Some(dp) if !dp.is_empty() => Some(read_date_part(dp, region, date1904)?),
        _ => None,
    };
    match (date, time) {
        (None, None) => None,
        (d, t) => Some(d.unwrap_or(0.0) + t.unwrap_or(0.0)),
    }
}

/// Text read where a number is wanted (`VALUE`, a text turned into a number by an operator) by `region`: a number, a fraction (`1 1/2`), a date or a time.
pub fn read_value(text: &str, region: &Region, date1904: bool) -> Option<f64> {
    if let Some(n) = read_number(text, region) {
        return Some(n.value);
    }
    let narrowed = native_digits_to_ascii(text);
    let t = narrowed.trim_matches([' ', '\u{3000}']);
    if let Some(n) = crate::eval::convert::parse_fraction(t) {
        return Some(n);
    }
    read_date_time(t, region, date1904)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(text: &str, region: &str) -> Option<f64> {
        read_number(text, &Region::named(region).unwrap()).map(|n| n.value)
    }

    #[test]
    fn the_table_has_the_regions_of_the_measurement() {
        let names = Region::names();
        assert_eq!(names.len(), 14);
        let de = Region::named("de-DE").unwrap();
        assert_eq!((de.decimal, de.thousands, de.list_separator, de.date_order), (',', '.', ';', DateOrder::Dmy));
        let fr = Region::named("fr-FR").unwrap();
        assert!(fr.thousands.is_whitespace());
        assert_eq!(Region::named("en-IN").unwrap().grouping, vec![3, 2]);
        assert!(Region::named("xx-XX").is_none());
    }

    #[test]
    fn numbers_by_the_separators_of_the_region() {
        assert_eq!(number("1,234.5", "en-US"), Some(1234.5));
        assert_eq!(number("1.234,5", "en-US"), None);
        assert_eq!(number("1.234,5", "de-DE"), Some(1234.5));
        assert_eq!(number("1,234.5", "de-DE"), None);
        assert_eq!(number("1,5", "de-DE"), Some(1.5));
        assert_eq!(number("1.234", "de-DE"), Some(1234.0));
        assert_eq!(number("1.234", "fr-FR"), None);
        assert_eq!(number("1 234,5", "fr-FR"), Some(1234.5));
        assert_eq!(number("1\u{a0}234,5", "fr-FR"), None, "a no-break space typed is not the separator");
        assert_eq!(number("1'234.5", "de-CH"), Some(1234.5));
        assert_eq!(number("12,34,567.89", "en-IN"), Some(1234567.89));
        assert_eq!(number("12,34,567.89", "en-US"), None);
        assert_eq!(number("1234,567", "en-US"), Some(1234567.0));
        assert_eq!(number("12,34", "en-US"), None);
        assert_eq!(number("5,5%", "de-DE"), Some(0.055));
        assert_eq!(number("(1,5)", "de-DE"), Some(-1.5));
        assert_eq!(number("1,5E3", "de-DE"), Some(1500.0));
        assert_eq!(number("--1", "en-US"), None);
        assert_eq!(number("5%%", "en-US"), None);
        assert_eq!(number("1e400", "en-US"), None);
    }

    #[test]
    fn dates_by_the_order_of_the_region() {
        let ymd = |y, m, d| serial_from_date(y, m, d, false) as f64;
        let read = |t: &str, r: &str| read_date_time(t, &Region::named(r).unwrap(), false);
        assert_eq!(read("3/4/2026", "en-US"), Some(ymd(2026, 3, 4)));
        assert_eq!(read("3/4/2026", "en-GB"), Some(ymd(2026, 4, 3)));
        assert_eq!(read("3/4/2026", "ja-JP"), None, "the year last is no date where the year is first");
        assert_eq!(read("13/2/2026", "de-DE"), Some(ymd(2026, 2, 13)));
        assert_eq!(read("13/2/2026", "en-US"), None);
        assert_eq!(read("2026/3/4", "de-DE"), Some(ymd(2026, 3, 4)));
        assert_eq!(read("3/4/26", "ja-JP"), Some(ymd(2003, 4, 26)));
        assert_eq!(read("1/1/29", "en-US"), Some(ymd(2029, 1, 1)));
        assert_eq!(read("1/1/30", "en-US"), Some(ymd(1930, 1, 1)));
        assert_eq!(read("3.4.2026", "de-DE"), Some(ymd(2026, 4, 3)));
        assert_eq!(read("3.4.2026", "en-US"), None);
        assert_eq!(read("3-4-2026", "de-DE"), Some(ymd(2026, 4, 3)));
        assert_eq!(read("4/13", "en-GB"), Some(ymd(2013, 4, 1)), "no day 13 of month 4/13: April of 2013");
        assert_eq!(read("2026/3", "ja-JP"), Some(ymd(2026, 3, 1)));
        assert_eq!(read("3 Apr 2026", "de-DE"), Some(ymd(2026, 4, 3)));
        assert_eq!(read("Apr 3, 2026", "en-US"), Some(ymd(2026, 4, 3)));
        assert_eq!(read("April 3 2026", "en-US"), None);
        assert_eq!(read("2 13 2026", "en-US"), None);
    }
}
