// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::borrow::Cow;
use std::cell::OnceCell;

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use icu_locale_core::Locale;

use crate::syntax::{Binary, Type, Unary};
use crate::value::{Fault, MISMATCH, OVERFLOW, Value};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[derive(Clone, Copy, Default)]
pub(crate) enum DateOrder {
    #[default]
    MonthDayYear,
    DayMonthYear,
    YearMonthDay,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Language {
    Arabic,
    Chinese(ChineseLocale),
    Dutch,
    English,
    French,
    German,
    Italian,
    Japanese,
    Korean,
    Persian,
    PortugueseBrazil,
    Spanish,
    Swedish,
    Turkish,
}

const ARABIC_MERIDIEM: [&str; 2] = ["ص", "م"];

#[derive(Clone, Copy, PartialEq, Eq)]
struct ChineseLocale {
    traditional: bool,
    short_date: &'static str,
    twelve_hour_clock: bool,
}

pub(crate) struct Regional {
    language: Language,
    pub(crate) date_order: DateOrder,
    number: Separators,
    currency_symbols: &'static [&'static str],
    overrides: Option<LocaleConventions>,
    pub(crate) hijri: Option<i8>,
}

struct LocaleConventions {
    number: Separators,
    number_digits: u32,
    number_leading_zero: bool,
    number_negative: Option<usize>,
    currency_negative: Option<usize>,
    percent_affixes: Option<[(String, String); 2]>,
    percent_positive: Option<usize>,
    percent_negative: Option<usize>,
    percent_symbol: String,
    negative_sign: String,
    money: Separators,
    currency_symbol: String,
    currency_digits: u32,
    currency_suffix: bool,
    currency_space: Option<char>,
    date_order: DateOrder,
    date_patterns: [RegionalDatePicture; 2],
    #[cfg(target_os = "macos")]
    medium_date_pattern: Option<RegionalDatePicture>,
    #[cfg(windows)]
    era_calendar: Option<windows::EraCalendar>,
    #[cfg(windows)]
    system_profile: bool,
    two_digit_year_max: Option<i32>,
    date_separator: String,
    time_separator: String,
    clock: Option<ClockConventions>,
    months: [[String; 12]; 2],
    alternative_months: [[String; 12]; 2],
    alternative_months_are_genitive: bool,
    weekdays: [[String; 7]; 2],
    #[cfg(target_os = "macos")]
    standalone_weekdays: [[String; 7]; 2],
    #[cfg(target_os = "macos")]
    narrow_months: [[String; 12]; 2],
    #[cfg(target_os = "macos")]
    narrow_weekdays: [[String; 7]; 2],
    week_rules: Option<(u32, u32)>,
}

#[cfg(target_os = "macos")]
const PROFILE_DATE_FIELDS: &str = "dMLygc";
#[cfg(not(target_os = "macos"))]
const PROFILE_DATE_FIELDS: &str = "dMLyg";

#[derive(Default)]
struct RegionalDatePicture {
    source: String,
    gregorian_only: bool,
    parser: OnceCell<Option<fancy_regex::Regex>>,
}

impl From<String> for RegionalDatePicture {
    fn from(source: String) -> Self {
        Self {
            source,
            gregorian_only: false,
            parser: OnceCell::new(),
        }
    }
}

impl RegionalDatePicture {
    fn parser(&self, date_order: DateOrder) -> Option<&fancy_regex::Regex> {
        self.parser
            .get_or_init(|| {
                let mut expression = String::from(r"(?i)\A");
                let mut order = String::new();
                let mut needs_picture = false;
                let mut previous_field = false;
                visit_profile_picture(&self.source, PROFILE_DATE_FIELDS, |part| {
                    let (token, width) = match part {
                        ProfilePicturePart::Literal(ch) => {
                            needs_picture |= !ch.is_whitespace() && !matches!(ch, '/' | '-' | ',');
                            previous_field = false;
                            expression.push_str(&fancy_regex::escape(ch.encode_utf8(&mut [0; 4])));
                            return Some(());
                        }
                        ProfilePicturePart::Field(token, width) => (token, width),
                    };
                    order.push(if token == 'L' { 'M' } else { token });
                    needs_picture |= previous_field;
                    previous_field = true;
                    expression.push_str(match (token, width) {
                        ('d', 1) => r"(?P<day>[0-9]{1,2})",
                        ('d', 2) => r"(?P<day>[0-9]{2})",
                        ('M' | 'L', 1) => r"(?P<month>[0-9]{1,2})",
                        ('M' | 'L', 2) => r"(?P<month>[0-9]{2})",
                        ('M' | 'L', 3 | 4) => r"(?P<month>.+?)",
                        #[cfg(target_os = "macos")]
                        ('M' | 'L', 5) => {
                            needs_picture = true;
                            if token == 'M' { r"(?P<narrow>.+?)" } else { r"(?P<standalone>.+?)" }
                        }
                        ('y', 1) => r"(?P<year>[0-9])",
                        ('y', 2) => r"(?P<year>[0-9]{2})",
                        ('y', 4 | 5) => r"(?P<year>[0-9]{4})",
                        // VBA CDate does not read a long date that contains a weekday.
                        _ => return None,
                    });
                    Some(())
                })?;
                let standard_order = match date_order {
                    DateOrder::MonthDayYear => "Mdy",
                    DateOrder::DayMonthYear => "dMy",
                    DateOrder::YearMonthDay => "yMd",
                };
                // Leave ordinary separated dates to the existing permissive parser.
                if order.len() != 3 || !needs_picture && order == standard_order {
                    return None;
                }
                expression.push_str(r"\z");
                fancy_regex::Regex::new(&expression).ok()
            })
            .as_ref()
    }
}

struct ClockConventions {
    picture: String,
    twenty_four_hour: bool,
    leading_zero: bool,
    marker_first: bool,
    designators: [String; 2],
}

impl ClockConventions {
    // Core Foundation distinguishes the two possible starts of each
    // hour cycle. Windows treats K and k as literal characters.
    const FIELDS: &'static str = if cfg!(target_os = "macos") { "hHKkmst" } else { "hHmst" };

    fn marker(&self, afternoon: bool, abbreviated: bool) -> &str {
        let marker = &self.designators[usize::from(afternoon)];
        if abbreviated && let Some((end, _)) = marker.char_indices().nth(1) {
            &marker[..end]
        } else {
            marker
        }
    }

    fn format_picture(&self, time: NaiveTime) -> Option<String> {
        use std::fmt::Write as _;

        format_profile_picture(&self.picture, Self::FIELDS, |text, token, width| {
            let width = width.min(2);
            let number = match token {
                'h' => time.hour12().1,
                'H' => time.hour(),
                'K' => time.hour() % 12,
                'k' => if time.hour() == 0 { 24 } else { time.hour() },
                'm' => time.minute(),
                's' => time.second(),
                't' => {
                    text.push_str(self.marker(time.hour() >= 12, width == 1));
                    return Some(());
                }
                _ => unreachable!(),
            };
            write!(text, "{number:0width$}").ok()
        })
    }

    fn parse_picture(&self, input: &str) -> Option<NaiveTime> {
        let input = input.to_lowercase();
        // Compact profiles such as Hmmss can place a one-digit hour
        // directly before a two-digit minute. Prefer the longest valid
        // match, retrying only fields with an ambiguous digit boundary.
        let mut alternatives = 0;
        if let Some(time) = self.parse_widths(&input, 0, &mut alternatives) {
            return Some(time);
        }
        (1..8).find_map(|short| {
            if short & !alternatives != 0 {
                return None;
            }
            self.parse_widths(&input, short, &mut alternatives)
        })
    }

    fn parse_widths(&self, input: &str, short: u8, alternatives: &mut u8) -> Option<NaiveTime> {
        let mut rest = input;
        let mut components = [None; 3];
        let mut field_bit = 1;
        let mut hour_field = 'H';
        let mut afternoon = None;
        visit_profile_picture(&self.picture, Self::FIELDS, |part| {
            match part {
                ProfilePicturePart::Literal(ch) => {
                    for ch in ch.to_lowercase() {
                        rest = rest.strip_prefix(ch)?;
                    }
                }
                ProfilePicturePart::Field('t', width) => {
                    let am = self.marker(false, width == 1).to_lowercase();
                    let pm = self.marker(true, width == 1).to_lowercase();
                    let morning = rest.strip_prefix(&am).filter(|_| !am.is_empty());
                    let evening = rest.strip_prefix(&pm).filter(|_| !pm.is_empty());
                    let (is_afternoon, remaining) = match (morning, evening) {
                        (Some(remaining), None) => (false, remaining),
                        (None, Some(remaining)) => (true, remaining),
                        (Some(a), Some(b)) if a.len() < b.len() => (false, a),
                        (Some(a), Some(b)) if b.len() < a.len() => (true, b),
                        _ => return None,
                    };
                    if afternoon.replace(is_afternoon).is_some() {
                        return None;
                    }
                    rest = remaining;
                }
                ProfilePicturePart::Field(field, width) => {
                    let index = match field {
                        'h' | 'H' | 'k' | 'K' => {
                            hour_field = field;
                            0
                        }
                        'm' => 1,
                        's' => 2,
                        _ => unreachable!("validated clock picture"),
                    };
                    let slot = &mut components[index];
                    if slot.is_some() {
                        return None;
                    }
                    let mut digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
                    if width == 1 && digits == 2 {
                        *alternatives |= field_bit;
                        if short & field_bit != 0 {
                            digits = 1;
                        }
                    }
                    field_bit <<= 1;
                    if digits < width.min(2) {
                        return None;
                    }
                    *slot = Some(rest[..digits].parse::<u32>().ok()?);
                    rest = &rest[digits..];
                }
            }
            Some(())
        })?;
        let [hour, minute, second] = components;
        let mut hour = hour?;
        if !rest.is_empty() || minute.is_none() && second.is_none() && afternoon.is_none() {
            return None;
        }
        match hour_field {
            'h' if !(1..=12).contains(&hour) => return None,
            'K' if hour > 11 => return None,
            'k' if !(1..=24).contains(&hour) => return None,
            'k' => hour %= 24,
            _ => {}
        }
        if let Some(afternoon) = afternoon {
            if matches!(hour_field, 'h' | 'K') {
                hour = hour % 12 + if afternoon { 12 } else { 0 };
            } else if afternoon != (hour >= 12) {
                return None;
            }
        }
        NaiveTime::from_hms_opt(hour, minute.unwrap_or(0), second.unwrap_or(0))
    }
}

fn format_profile_picture(
    picture: &str,
    fields: &str,
    mut format_field: impl FnMut(&mut String, char, usize) -> Option<()>,
) -> Option<String> {
    // limit-ok: picture string bounded by VBA string MAX_TEXT_BYTES
    let mut text = String::with_capacity(picture.len());
    visit_profile_picture(picture, fields, |part| match part {
        ProfilePicturePart::Literal(ch) => {
            text.push(ch);
            Some(())
        }
        ProfilePicturePart::Field(token, width) => format_field(&mut text, token, width),
    })?;
    (!text.is_empty()).then_some(text)
}

enum ProfilePicturePart {
    Literal(char),
    Field(char, usize),
}

fn visit_profile_picture(
    picture: &str,
    fields: &str,
    mut visit: impl FnMut(ProfilePicturePart) -> Option<()>,
) -> Option<()> {
    let mut chars = picture.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            if chars.next_if_eq(&ch).is_some() {
                visit(ProfilePicturePart::Literal(ch))?;
            } else {
                quoted = !quoted;
            }
        } else if !quoted && fields.contains(ch) {
            let width = 1 + std::iter::from_fn(|| chars.next_if_eq(&ch)).count();
            visit(ProfilePicturePart::Field(ch, width))?;
        } else {
            visit(ProfilePicturePart::Literal(ch))?;
        }
    }
    (!quoted).then_some(())
}

#[derive(Clone)]
struct Separators {
    decimal: Cow<'static, str>,
    group: Option<Cow<'static, str>>,
    grouping: DigitGrouping,
}

#[derive(Clone, Copy)]
struct DigitGrouping {
    // Windows reports at most nine characters, enough for five explicit sizes.
    widths: [usize; 5],
    repeating: Option<usize>,
}

impl DigitGrouping {
    fn repeat_after_first(first: usize, following: usize) -> Self {
        Self {
            widths: [first, 0, 0, 0, 0],
            repeating: Some(following),
        }
    }

    #[cfg(any(windows, test))]
    fn parse(pattern: &str) -> Option<Self> {
        if pattern.len() > 9 {
            return None;
        }
        let mut widths = [0; 5];
        let mut count = 0_usize;
        let mut repeating = None;
        let mut groups = pattern.split(';').peekable();
        while let Some(group) = groups.next() {
            let width = group.parse::<usize>().ok()?;
            if width == 0 {
                if groups.peek().is_some() {
                    return None;
                }
                repeating = count.checked_sub(1).map(|last| widths[last]);
            } else {
                *widths.get_mut(count)? = width;
                count += 1;
            }
        }
        Some(Self { widths, repeating })
    }

    fn explicit(&self) -> impl Iterator<Item = usize> + '_ {
        self.widths.iter().copied().take_while(|&width| width != 0)
    }
}

fn write_number_magnitude(
    output: &mut String,
    whole: &str,
    fraction: &str,
    separators: &Separators,
    leading: bool,
    grouping: bool,
) {
    if whole != "0" || leading || fraction.is_empty() {
        for (index, character) in whole.char_indices() {
            if grouping && index > 0 && separators.boundary(whole.len() - index) {
                output.push_str(separators.group.as_deref().unwrap_or_default());
            }
            output.push(character);
        }
    }
    if !fraction.is_empty() {
        output.push_str(&separators.decimal);
        output.push_str(fraction);
    }
}

impl Separators {
    fn preset(decimal: &'static str, group: &'static str) -> Self {
        Self {
            decimal: Cow::Borrowed(decimal),
            group: Some(Cow::Borrowed(group)),
            grouping: DigitGrouping::repeat_after_first(3, 3),
        }
    }

    fn exponent_index(&self, text: &str) -> Option<usize> {
        const EXPONENT: [char; 4] = ['e', 'E', 'd', 'D'];
        let delimiters = [
            self.decimal.as_ref(),
            self.group.as_deref().unwrap_or_default(),
        ];
        if !delimiters
            .iter()
            .any(|separator| separator.contains(EXPONENT))
        {
            return text.find(EXPONENT);
        }
        let mut index = 0;
        while let Some(ch) = text[index..].chars().next() {
            let rest = &text[index..];
            let skip = delimiters
                .iter()
                .filter(|separator| rest.starts_with(**separator))
                .map(|separator| separator.len())
                .max()
                .unwrap_or_default();
            if skip != 0 {
                index += skip;
            } else if EXPONENT.contains(&ch) {
                return Some(index);
            } else {
                index += ch.len_utf8();
            }
        }
        None
    }

    fn boundary(&self, remaining: usize) -> bool {
        let mut boundary = 0;
        for width in self.grouping.explicit() {
            boundary += width;
            if remaining <= boundary {
                return remaining == boundary;
            }
        }
        self.grouping
            .repeating
            .is_some_and(|width| (remaining - boundary).is_multiple_of(width))
    }

    fn valid_groups(&self, whole: &str, separator: &str) -> bool {
        let mut groups = whole.rsplit(separator).peekable();
        let mut widths = self
            .grouping
            .explicit()
            .chain(self.grouping.repeating.into_iter().cycle());
        while let Some(group) = groups.next() {
            if group.is_empty() || !group.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            let width = widths.next();
            if groups.peek().is_none() {
                return width.is_none_or(|width| group.len() <= width);
            }
            if width != Some(group.len()) {
                return false;
            }
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(crate) enum NumberStyle {
    Number,
    Currency,
    Percent,
}

impl Regional {
    pub(crate) fn effective_date_order(&self) -> DateOrder {
        self.overrides.as_ref().map_or(self.date_order, |profile| profile.date_order)
    }

    pub(crate) fn two_digit_year_max(&self) -> i32 {
        if self.hijri.is_some() {
            return 1499;
        }
        self.overrides
            .as_ref()
            .and_then(|settings| settings.two_digit_year_max)
            .unwrap_or(2029)
    }

    pub(crate) fn normalize_local_digits<'a>(&self, text: &'a str, hijri: bool) -> Cow<'a, str> {
        if !hijri && !matches!(self.language, Language::Arabic | Language::Persian) {
            return Cow::Borrowed(text);
        }
        let digits = |ch| match ch {
            '٠'..='٩' => char::from(b'0' + (ch as u32 - u32::from('٠')) as u8),
            '۰'..='۹' => char::from(b'0' + (ch as u32 - u32::from('۰')) as u8),
            _ => ch,
        };
        if text.chars().any(|ch| digits(ch) != ch) {
            Cow::Owned(text.chars().map(digits).collect())
        } else {
            Cow::Borrowed(text)
        }
    }

    pub(crate) fn set_hijri(&mut self, enabled: bool) {
        #[cfg(windows)]
        {
            self.hijri = enabled.then(windows::hijri_adjustment);
        }
        #[cfg(not(windows))]
        {
            self.hijri = enabled.then_some(0);
        }
    }

    pub(crate) fn prepare_conversion(&self, value: Value, kind: &Type) -> Result<Value, Fault> {
        self.prepare_conversion_with_date(value, kind, crate::date::system_date)
    }

    pub(crate) fn prepare_conversion_with_date(
        &self,
        value: Value,
        kind: &Type,
        today: impl Fn() -> Option<NaiveDate>,
    ) -> Result<Value, Fault> {
        if let (Value::Date(serial), Type::String | Type::FixedString(_)) = (&value, kind) {
            return crate::date::format_datetime(*serial, 0, self).map(Value::Text);
        }
        if matches!(kind, Type::String | Type::FixedString(_))
            && let Some(text) = value.floating_coercion_text(self.number_decimal_separator())
        {
            return Ok(Value::Text(text));
        }
        if matches!(kind, Type::String | Type::FixedString(_)) && value.worksheet_number().is_some()
        {
            let text = self.format_number(&value.text(), NumberStyle::Number, true, false, false);
            return Ok(Value::Text(text));
        }
        let Value::Text(text) = value else {
            return Ok(value);
        };
        match kind {
            Type::Date => match crate::date::parse_localized_with_date(&text, self, today) {
                Ok(serial) => Ok(Value::Date(serial)),
                Err(MISMATCH) => {
                    // A normalized serial is numeric and must stay out of date parsing.
                    Value::Text(self.normalize_coercion_number(&text, false)?.into_owned())
                        .convert(&Type::Double)
                        .map_err(|fault| if fault == OVERFLOW { MISMATCH } else { fault })
                }
                Err(fault) => Err(fault),
            },
            Type::Boolean
                if matches!(text.as_str(), "#TRUE#" | "#FALSE#")
                    || text.eq_ignore_ascii_case("true")
                    || text.eq_ignore_ascii_case("false") =>
            {
                Ok(Value::Text(text))
            }
            Type::Byte
            | Type::Integer
            | Type::Long
            | Type::LongLong
            | Type::Single
            | Type::Double
            | Type::Currency
            | Type::Boolean => Ok(Value::Text(
                self.normalize_coercion_number(&text, *kind == Type::Currency)?
                    .into_owned(),
            )),
            _ => Ok(Value::Text(text)),
        }
    }

    pub(crate) fn boolean(&self, value: Value) -> Result<bool, Fault> {
        self.prepare_conversion(value, &Type::Boolean)?.truth()
    }

    pub(crate) fn unary(
        &self,
        operator: Unary,
        value: Value,
        variant: bool,
    ) -> Result<Value, Fault> {
        let value = match operator {
            Unary::Keep => value,
            Unary::Negate => self.prepare_conversion(value, &Type::Double)?,
            Unary::Not => self.prepare_conversion(value, &Type::Long)?,
        };
        value.unary_with_variant(operator, variant)
    }

    pub(crate) fn prepare_binary(
        &self,
        operator: Binary,
        left: Value,
        right: Value,
        variants: [bool; 2],
    ) -> Result<(Value, Value), Fault> {
        self.prepare_binary_with_date(operator, left, right, variants, crate::date::system_date)
    }

    pub(crate) fn prepare_binary_with_date(
        &self,
        operator: Binary,
        left: Value,
        right: Value,
        variants: [bool; 2],
        today: impl Fn() -> Option<NaiveDate>,
    ) -> Result<(Value, Value), Fault> {
        if matches!(
            operator,
            Binary::Equal
                | Binary::NotEqual
                | Binary::Less
                | Binary::LessEqual
                | Binary::Greater
                | Binary::GreaterEqual
        ) {
            return match (&left, &right) {
                (other, Value::Text(_))
                    if !other.is_numeric_subtype() || variants != [true, true] =>
                {
                    let right = self.prepare_relational_string(other, right, today)?;
                    Ok((left, right))
                }
                (Value::Text(_), other)
                    if !other.is_numeric_subtype() || variants != [true, true] =>
                {
                    let left = self.prepare_relational_string(other, left, today)?;
                    Ok((left, right))
                }
                _ => Ok((left, right)),
            };
        }
        let kind = match operator {
            Binary::And | Binary::Or | Binary::Xor | Binary::Eqv | Binary::Imp => Type::Long,
            Binary::Concat => Type::String,
            _ if left == Value::Null || right == Value::Null => return Ok((left, right)),
            Binary::Like => Type::String,
            Binary::Add if left.is_string() && right.is_string() => return Ok((left, right)),
            Binary::Add | Binary::Subtract
                if matches!(left, Value::Currency(_)) || matches!(right, Value::Currency(_)) =>
            {
                Type::Currency
            }
            Binary::Add
            | Binary::Subtract
            | Binary::Multiply
            | Binary::Divide
            | Binary::IntegerDivide
            | Binary::Mod
            | Binary::Power => Type::Double,
            _ => return Ok((left, right)),
        };
        Ok((
            self.prepare_conversion(left, &kind)?,
            self.prepare_conversion(right, &kind)?,
        ))
    }

    fn prepare_relational_string(
        &self,
        other: &Value,
        string: Value,
        today: impl Fn() -> Option<NaiveDate>,
    ) -> Result<Value, Fault> {
        let kind = match other {
            Value::Byte(_) => Type::Byte,
            Value::Integer(_) => Type::Integer,
            Value::Long(_) => Type::Long,
            Value::LongLong(_) => Type::LongLong,
            Value::Single(_) => Type::Single,
            Value::Double(_) => Type::Double,
            Value::Currency(_) => Type::Currency,
            Value::Date(_) => Type::Date,
            Value::Boolean(_) => Type::Boolean,
            Value::Decimal(_) => {
                return self.prepare_conversion(string, &Type::Double)?.decimal();
            }
            _ => return Ok(string),
        };
        self.prepare_conversion_with_date(string, &kind, today)?
            .convert(&kind)
    }

    pub(crate) fn turkish_case(&self, character: char, upper: bool) -> Option<char> {
        if self.language != Language::Turkish {
            return None;
        }
        match (character, upper) {
            ('i', true) => Some('İ'),
            ('I', false) => Some('ı'),
            ('İ', false) => Some('i'),
            _ => None,
        }
    }

    #[cfg(windows)]
    pub(crate) fn system_boolean_picture(&self, enabled: bool, style: &str) -> Option<String> {
        if !self.overrides.as_ref()?.system_profile {
            return None;
        }
        windows::boolean_picture(enabled, style)
    }

    #[cfg(windows)]
    pub(crate) fn system_date_picture(
        &self, serial: f64, picture: &[u16], first_day: u32, min_days: u32,
    ) -> Option<Vec<u16>> {
        if !self.overrides.as_ref()?.system_profile {
            return None;
        }
        windows::date_picture(serial, self.hijri.is_some(), picture, first_day, min_days)
    }

    #[cfg(windows)]
    pub(crate) fn system_medium_date(&self, serial: f64) -> Option<String> {
        // OleAut32 always uses the user's locale. Never apply it to an
        // explicitly selected workbook locale or captured test profile.
        if !self.overrides.as_ref()?.system_profile {
            return None;
        }
        windows::medium_date(serial, self.hijri.is_some())
    }

    pub(crate) fn format_medium_date_parts(
        &self,
        year: i32,
        month: u32,
        day: u32,
        windows_formats: bool,
    ) -> String {
        #[cfg(target_os = "macos")]
        if !windows_formats
            && let Some(picture) = self
                .overrides
                .as_ref()
                .and_then(|settings| settings.medium_date_pattern.as_ref())
            && (self.hijri.is_none() || !picture.gregorian_only)
            && let Some(date) = (match self.hijri {
                Some(adjustment) => crate::hijri::date(year, month, day, adjustment),
                None => NaiveDate::from_ymd_opt(year, month, day),
            })
            && let Some(formatted) = self.format_profile_date(date, &picture.source)
        {
            return formatted;
        }
        if self.is_chinese() && self.hijri.is_none() {
            return format!("{year}年{month}月{day}日");
        }
        if self.language == Language::Korean && self.overrides.is_none() && self.hijri.is_none() {
            return format!("{year}. {month}. {day}.");
        }
        if self.language == Language::Dutch && self.overrides.is_none() && self.hijri.is_none() {
            return format!("{day} {} {year}", self.month_name(month, true));
        }
        if self.language == Language::Swedish && self.overrides.is_none() && self.hijri.is_none() {
            return format!("{day} {} {year}", self.month_name(month, true));
        }
        let year = year.rem_euclid(100);
        if windows_formats && self.language == Language::Japanese {
            return format!("{year:02}-{month:02}-{day:02}");
        }
        let month = self.picture_month(month, true, true);
        let month = if !windows_formats && self.hijri.is_none() {
            month.trim_end_matches('.')
        } else {
            &month
        };
        format!("{day:02}-{month}-{year:02}")
    }

    pub(crate) fn format_date(&self, date: NaiveDate, long: bool) -> Result<String, Fault> {
        self.format_date_for_host(date, long, cfg!(windows))
    }

    pub(crate) fn format_date_for_host(
        &self,
        date: NaiveDate,
        long: bool,
        windows_formats: bool,
    ) -> Result<String, Fault> {
        #[cfg(windows)]
        if self.hijri.is_none()
            && let Some(formatted) = self.overrides.as_ref()
                .and_then(|profile| profile.era_calendar.as_ref())
                .and_then(|calendar| calendar.format(date, long))
        {
            return Ok(formatted);
        }
        if let Some(formatted) = self.overrides.as_ref().and_then(|profile| {
            let picture = &profile.date_patterns[usize::from(long)];
            if self.hijri.is_some() && picture.gregorian_only {
                return None;
            }
            self.format_profile_date(date, &picture.source)
        }) {
            return Ok(formatted);
        }
        if let Some(adjustment) = self.hijri {
            let (year, month, day) = crate::hijri::parts(date, adjustment).ok_or(OVERFLOW)?;
            let sep = self.date_separator();
            return Ok(if long && self.language == Language::Japanese {
                let formatted = format!("{year}年{month}月{day}日");
                if windows_formats {
                    formatted
                } else {
                    let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                    format!("{formatted} {weekday}")
                }
            } else if long {
                format!("{day} {} {year}", self.month_name(month, false))
            } else {
                match self.effective_date_order() {
                    DateOrder::MonthDayYear => format!("{month}{sep}{day}{sep}{year}"),
                    DateOrder::DayMonthYear => format!("{day:02}{sep}{month:02}{sep}{year}"),
                    DateOrder::YearMonthDay => format!("{year}{sep}{month:02}{sep}{day:02}"),
                }
            });
        }
        let pattern = match (self.language, self.effective_date_order(), long) {
            (Language::Japanese, _, true) if windows_formats => "%Y年%-m月%-d日",
            (Language::Japanese, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                return Ok(format!("{} {weekday}", date.format("%Y年%-m月%-d日")));
            }
            (Language::Japanese, _, false) => "%Y/%m/%d",
            (Language::Chinese(_), _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                return Ok(format!("{} {weekday}", date.format("%Y年%-m月%-d日")));
            }
            (Language::Chinese(chinese), _, false) => chinese.short_date,
            (Language::Korean, _, true) => "%Y년 %-m월 %-d일",
            (Language::Korean, _, false) => "%y. %-m. %-d.",
            (Language::German, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                let month = self.month_name(date.month(), false);
                return Ok(format!(
                    "{weekday}, {}. {month} {}",
                    date.day(),
                    date.year()
                ));
            }
            (Language::German, _, false) if self.swiss_german() => "%d.%m.%Y",
            (Language::German, _, false) => "%d/%m/%Y",
            (Language::Dutch | Language::French | Language::Italian | Language::Swedish, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                let month = self.month_name(date.month(), false);
                return Ok(format!("{weekday} {} {month} {}", date.day(), date.year()));
            }
            (Language::PortugueseBrazil, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                let month = self.month_name(date.month(), false);
                return Ok(format!(
                    "{weekday}, {} de {month} de {}",
                    date.day(),
                    date.year()
                ));
            }
            (Language::Spanish, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                let month = self.month_name(date.month(), false);
                return Ok(format!(
                    "{weekday}, {} de {month} de {}",
                    date.day(),
                    date.year()
                ));
            }
            (Language::Spanish, _, false) => "%-d/%-m/%Y",
            (Language::Turkish, _, true) => {
                let weekday = self.weekday_name(date.weekday().num_days_from_sunday(), false);
                let month = self.month_name(date.month(), false);
                return Ok(format!("{} {month} {} {weekday}", date.day(), date.year()));
            }
            (Language::Turkish, _, false) => "%-d/%-m/%Y",
            (_, DateOrder::DayMonthYear, true) => "%A, %-d %B %Y",
            (_, DateOrder::DayMonthYear, false) => "%d/%m/%Y",
            (_, DateOrder::YearMonthDay, false) => "%Y/%m/%d",
            (_, _, true) => "%A, %B %-d, %Y",
            (_, _, false) => "%-m/%-d/%Y",
        };
        let mut text = date.format(pattern).to_string();
        if !long {
            text = text.replace('/', self.date_separator());
        }
        Ok(text)
    }

    fn format_profile_date(&self, date: NaiveDate, picture: &str) -> Option<String> {
        use std::fmt::Write as _;
        let (year, month, day) = match self.hijri {
            Some(adjustment) => crate::hijri::parts(date, adjustment)?,
            None => (date.year(), date.month(), date.day()),
        };
        let mut numeric_day = false;
        if picture.contains("MMM") {
            visit_profile_picture(picture, "d", |part| {
                numeric_day |= matches!(part, ProfilePicturePart::Field('d', 1 | 2));
                Some(())
            })?;
        }
        format_profile_picture(picture, PROFILE_DATE_FIELDS, |text, token, width| {
            match (token, width) {
                ('d', 1 | 2) => write!(text, "{:0width$}", day).ok()?,
                #[cfg(target_os = "macos")]
                ('c' | 'd', 5) => {
                    let index = date.weekday().num_days_from_sunday() as usize;
                    let symbol = &self.overrides.as_ref()?.narrow_weekdays[usize::from(token == 'c')][index];
                    if symbol.is_empty() {
                        return None;
                    }
                    text.push_str(symbol);
                }
                #[cfg(target_os = "macos")]
                ('M' | 'L', 5) => {
                    // Gregorian narrow names are not Hijri month names.
                    if self.hijri.is_some() {
                        text.push_str(&self.month_name(month, false));
                    } else {
                        let index = (month - 1) as usize;
                        let symbol = &self.overrides.as_ref()?.narrow_months[usize::from(token == 'L')][index];
                        if symbol.is_empty() {
                            return None;
                        }
                        text.push_str(symbol);
                    }
                }
                #[cfg(target_os = "macos")]
                ('c', 3 | 4) => {
                    let index = date.weekday().num_days_from_sunday();
                    let name = &self.overrides.as_ref()?.standalone_weekdays[usize::from(width == 3)][index as usize];
                    if name.is_empty() {
                        text.push_str(&self.weekday_name(index, width == 3));
                    } else {
                        text.push_str(name);
                    }
                }
                ('d', 3 | 4) => text.push_str(
                    &self.weekday_name(date.weekday().num_days_from_sunday(), width == 3),
                ),
                ('M' | 'L', 1 | 2) => write!(text, "{:0width$}", month).ok()?,
                // ICU distinguishes contextual M and stand-alone L even
                // when there is no day. Windows uses M for both forms.
                ('M', 3 | 4) if self.overrides.as_ref().is_some_and(|s| !s.alternative_months_are_genitive) => {
                    text.push_str(&self.month_name(month, width == 3));
                }
                ('M', 3 | 4) => text.push_str(&self.picture_month(month, width == 3, numeric_day)),
                ('L', 3 | 4) => {
                    let abbreviated = width == 3;
                    let name = self
                        .overrides
                        .as_ref()
                        .filter(|settings| {
                            self.hijri.is_none() && !settings.alternative_months_are_genitive
                        })
                        .map(|settings| {
                            settings.alternative_months[usize::from(abbreviated)]
                                [(month - 1) as usize]
                                .as_str()
                        })
                        .filter(|name| !name.is_empty());
                    match name {
                        Some(name) => text.push_str(name),
                        None => text.push_str(&self.month_name(month, abbreviated)),
                    }
                }
                ('y', 1) => write!(text, "{}", year.rem_euclid(10)).ok()?,
                ('y', 2) => write!(text, "{:02}", year.rem_euclid(100)).ok()?,
                ('y', 4 | 5) => write!(text, "{:04}", year).ok()?,
                ('g', 1 | 2) => {}
                _ => return None,
            }
            Some(())
        })
    }

    pub(crate) fn parse_profile_date(&self, input: &str) -> Option<(i32, u32, u32)> {
        let settings = self.overrides.as_ref()?;
        let pictures = settings.date_patterns.iter();
        #[cfg(target_os = "macos")]
        let pictures = pictures.chain(settings.medium_date_pattern.iter());
        let mut pictures = pictures;
        pictures.find_map(|picture| {
            if self.hijri.is_some() && picture.gregorian_only {
                return None;
            }
            let matches = picture.parser(self.effective_date_order())?.captures(input).ok()??;
            let day = matches.name("day")?.as_str().parse().ok()?;
            let year = matches.name("year")?.as_str().parse().ok()?;
            #[cfg(target_os = "macos")]
            for (field, names) in ["narrow", "standalone"].into_iter().zip(&settings.narrow_months) {
                let Some(symbol) = matches.name(field) else { continue };
                let symbol = symbol.as_str();
                if self.hijri.is_some() {
                    let month = u32::try_from(crate::hijri::named_month(symbol)?).ok()?;
                    return Some((year, month, day));
                }
                // Narrow symbols can collide, for example J in English. Do not
                // silently select January for an ambiguous June or July.
                let mut candidates = names.iter().enumerate().filter(|(_, name)| name.as_str() == symbol);
                let month = candidates.next()?.0 as u32 + 1;
                return candidates.next().is_none().then_some((year, month, day));
            }
            let month = matches.name("month")?.as_str();
            let month = month.parse().ok().or_else(|| {
                let month = if self.hijri.is_some() {
                    crate::hijri::named_month(month)
                } else {
                    self.localized_month(month)
                }?;
                u32::try_from(month).ok()
            })?;
            Some((year, month, day))
        })
    }

    // The caller validates Gregorian month numbers and Sunday-based indexes.
    pub(crate) fn picture_month(&self, month: u32, abbreviated: bool, numeric_day: bool) -> String {
        // Custom VBA mmm/mmmm fields select the grammatical case by
        // context. Which array holds that case depends on the OS.
        if self.hijri.is_none()
            && let Some(settings) = self.overrides.as_ref()
            && settings.alternative_months_are_genitive == numeric_day
        {
            let name = &settings.alternative_months[usize::from(abbreviated)][(month - 1) as usize];
            if !name.is_empty() {
                return name.clone();
            }
        }
        self.month_name(month, abbreviated)
    }

    pub(crate) fn month_name(&self, month: u32, abbreviated: bool) -> String {
        if self.hijri.is_some() {
            let names = match self.language {
                Language::Japanese => crate::hijri::EXCEL_ARABIC_MONTHS,
                Language::Arabic => crate::hijri::ARABIC_MONTHS,
                _ => crate::hijri::MONTHS,
            };
            return names[(month - 1) as usize].into();
        }
        const GERMAN: [&str; 12] = [
            "Januar",
            "Februar",
            "März",
            "April",
            "Mai",
            "Juni",
            "Juli",
            "August",
            "September",
            "Oktober",
            "November",
            "Dezember",
        ];
        const GERMAN_SHORT: [&str; 12] = [
            "Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez",
        ];
        const FRENCH: [&str; 12] = [
            "janvier",
            "février",
            "mars",
            "avril",
            "mai",
            "juin",
            "juillet",
            "août",
            "septembre",
            "octobre",
            "novembre",
            "décembre",
        ];
        const FRENCH_SHORT: [&str; 12] = [
            "janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.",
            "nov.", "déc.",
        ];
        const BRAZILIAN_PORTUGUESE: [&str; 12] = [
            "janeiro",
            "fevereiro",
            "março",
            "abril",
            "maio",
            "junho",
            "julho",
            "agosto",
            "setembro",
            "outubro",
            "novembro",
            "dezembro",
        ];
        const BRAZILIAN_PORTUGUESE_SHORT: [&str; 12] = [
            "jan.", "fev.", "mar.", "abr.", "mai.", "jun.", "jul.", "ago.", "set.", "out.", "nov.",
            "dez.",
        ];
        const SPANISH: [&str; 12] = [
            "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
            "septiembre", "octubre", "noviembre", "diciembre",
        ];
        const SPANISH_SHORT: [&str; 12] = [
            "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic",
        ];
        const ITALIAN: [&str; 12] = [
            "gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto",
            "settembre", "ottobre", "novembre", "dicembre",
        ];
        const ITALIAN_SHORT: [&str; 12] = [
            "gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic",
        ];
        const TURKISH: [&str; 12] = [
            "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül",
            "Ekim", "Kasım", "Aralık",
        ];
        const TURKISH_SHORT: [&str; 12] = [
            "Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara",
        ];
        let index = (month - 1) as usize;
        if let Some(settings) = &self.overrides {
            let name = &settings.months[usize::from(abbreviated)][index];
            if !name.is_empty() {
                return name.clone();
            }
        }
        match (self.language, abbreviated) {
            (Language::Japanese, _) => format!("{month}月"),
            (Language::Chinese(chinese), false) if !chinese.traditional => [
                "一月",
                "二月",
                "三月",
                "四月",
                "五月",
                "六月",
                "七月",
                "八月",
                "九月",
                "十月",
                "十一月",
                "十二月",
            ][index]
                .into(),
            (Language::Chinese(_), _) => format!("{month}月"),
            (Language::Korean, _) => format!("{month}월"),
            (Language::Dutch, true) => ["jan", "feb", "mrt", "apr", "mei", "jun", "jul", "aug", "sep", "okt", "nov", "dec"][index].into(),
            (Language::Dutch, false) => [
                "januari", "februari", "maart", "april", "mei", "juni", "juli", "augustus",
                "september", "oktober", "november", "december",
            ][index].into(),
            (Language::Swedish, true) => [
                "jan.", "feb.", "mars", "apr.", "maj", "juni", "juli", "aug.", "sep.", "okt.",
                "nov.", "dec.",
            ][index].into(),
            (Language::Swedish, false) => [
                "januari", "februari", "mars", "april", "maj", "juni", "juli", "augusti",
                "september", "oktober", "november", "december",
            ][index].into(),
            (Language::Spanish, true) => SPANISH_SHORT[index].into(),
            (Language::Spanish, false) => SPANISH[index].into(),
            (Language::Italian, true) => ITALIAN_SHORT[index].into(),
            (Language::Italian, false) => ITALIAN[index].into(),
            (Language::Turkish, true) => TURKISH_SHORT[index].into(),
            (Language::Turkish, false) => TURKISH[index].into(),
            (Language::German, true) => GERMAN_SHORT[index].into(),
            (Language::German, false) => GERMAN[index].into(),
            (Language::French, true) => FRENCH_SHORT[index].into(),
            (Language::French, false) => FRENCH[index].into(),
            (Language::PortugueseBrazil, true) => BRAZILIAN_PORTUGUESE_SHORT[index].into(),
            (Language::PortugueseBrazil, false) => BRAZILIAN_PORTUGUESE[index].into(),
            _ => NaiveDate::from_ymd_opt(2000, month, 1)
                .expect("validated Gregorian month")
                .format(if abbreviated { "%b" } else { "%B" })
                .to_string(),
        }
    }

    pub(crate) fn localized_month(&self, text: &str) -> Option<i32> {
        if self.overrides.is_none()
            && !matches!(
                self.language,
                Language::Chinese(_)
                    | Language::Dutch
                    | Language::French
                    | Language::German
                    | Language::Italian
                    | Language::PortugueseBrazil
                    | Language::Spanish
                    | Language::Swedish
                    | Language::Turkish
            )
        {
            return None;
        }
        let lowercase = |text: &str| {
            let text = text.trim_end_matches('.');
            if self.language == Language::Turkish {
                text.replace('I', "ı").replace('İ', "i").to_lowercase()
            } else {
                text.to_lowercase()
            }
        };
        let text = lowercase(text);
        if text.is_empty() {
            return None;
        }
        (1..=12)
            .find(|&month| {
                [false, true]
                    .into_iter()
                    .any(|abbreviated| lowercase(&self.month_name(month, abbreviated)) == text)
                    || self.overrides.as_ref().is_some_and(|settings| {
                        settings
                            .alternative_months
                            .iter()
                            .any(|months| lowercase(&months[(month - 1) as usize]) == text)
                    })
            })
            .map(|month| month as i32)
    }

    pub(crate) fn picture_weekday(&self, date: NaiveDate, abbreviated: bool) -> String {
        if self.language == Language::Japanese && self.hijri.is_some() {
            date.format(if abbreviated { "%a" } else { "%A" }).to_string()
        } else {
            self.weekday_name(date.weekday().num_days_from_sunday(), abbreviated)
        }
    }

    pub(crate) fn weekday_name(&self, weekday: u32, abbreviated: bool) -> String {
        const ARABIC: [&str; 7] = [
            "الأحد", "الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت",
        ];
        const JAPANESE: [&str; 7] = ["日", "月", "火", "水", "木", "金", "土"];
        const GERMAN: [&str; 7] = [
            "Sonntag",
            "Montag",
            "Dienstag",
            "Mittwoch",
            "Donnerstag",
            "Freitag",
            "Samstag",
        ];
        const GERMAN_SHORT: [&str; 7] = ["So", "Mo", "Di", "Mi", "Do", "Fr", "Sa"];
        const FRENCH: [&str; 7] = [
            "dimanche", "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi",
        ];
        const FRENCH_SHORT: [&str; 7] = ["dim.", "lun.", "mar.", "mer.", "jeu.", "ven.", "sam."];
        const BRAZILIAN_PORTUGUESE: [&str; 7] = [
            "domingo",
            "segunda-feira",
            "terça-feira",
            "quarta-feira",
            "quinta-feira",
            "sexta-feira",
            "sábado",
        ];
        const BRAZILIAN_PORTUGUESE_SHORT: [&str; 7] =
            ["dom.", "seg.", "ter.", "qua.", "qui.", "sex.", "sáb."];
        const SPANISH: [&str; 7] = [
            "domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado",
        ];
        const SPANISH_SHORT: [&str; 7] = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
        const ITALIAN: [&str; 7] = [
            "domenica", "lunedì", "martedì", "mercoledì", "giovedì", "venerdì", "sabato",
        ];
        const ITALIAN_SHORT: [&str; 7] = ["dom", "lun", "mar", "mer", "gio", "ven", "sab"];
        const TURKISH: [&str; 7] = [
            "Pazar",
            "Pazartesi",
            "Salı",
            "Çarşamba",
            "Perşembe",
            "Cuma",
            "Cumartesi",
        ];
        const TURKISH_SHORT: [&str; 7] = ["Paz", "Pzt", "Sal", "Çar", "Per", "Cum", "Cmt"];
        let index = weekday as usize;
        if let Some(settings) = &self.overrides {
            let name = &settings.weekdays[usize::from(abbreviated)][index];
            if !name.is_empty() {
                return name.clone();
            }
        }
        match (self.language, abbreviated) {
            (Language::Arabic, true) => ARABIC[index].trim_start_matches("ال").into(),
            (Language::Arabic, false) => ARABIC[index].into(),
            (Language::Japanese, true) => JAPANESE[index].into(),
            (Language::Japanese, false) => format!("{}曜日", JAPANESE[index]),
            (Language::Chinese(chinese), _) => {
                let prefix = match (chinese.traditional, abbreviated) {
                    (_, false) => "星期",
                    (true, true) => "週",
                    (false, true) => "周",
                };
                format!(
                    "{prefix}{}",
                    ["日", "一", "二", "三", "四", "五", "六"][index]
                )
            }
            (Language::Korean, true) => ["일", "월", "화", "수", "목", "금", "토"][index].into(),
            (Language::Dutch, true) => ["zo", "ma", "di", "wo", "do", "vr", "za"][index].into(),
            (Language::Dutch, false) => [
                "zondag", "maandag", "dinsdag", "woensdag", "donderdag", "vrijdag", "zaterdag",
            ][index].into(),
            (Language::Korean, false) => ["일요일", "월요일", "화요일", "수요일", "목요일", "금요일", "토요일"][index].into(),
            (Language::Swedish, true) => ["sön", "mån", "tis", "ons", "tor", "fre", "lör"][index].into(),
            (Language::Swedish, false) => [
                "söndag", "måndag", "tisdag", "onsdag", "torsdag", "fredag", "lördag",
            ][index].into(),
            (Language::Spanish, true) => SPANISH_SHORT[index].into(),
            (Language::Spanish, false) => SPANISH[index].into(),
            (Language::Italian, true) => ITALIAN_SHORT[index].into(),
            (Language::Italian, false) => ITALIAN[index].into(),
            (Language::Turkish, true) => TURKISH_SHORT[index].into(),
            (Language::Turkish, false) => TURKISH[index].into(),
            (Language::German, true) => GERMAN_SHORT[index].into(),
            (Language::German, false) => GERMAN[index].into(),
            (Language::French, true) => FRENCH_SHORT[index].into(),
            (Language::French, false) => FRENCH[index].into(),
            (Language::PortugueseBrazil, true) => BRAZILIAN_PORTUGUESE_SHORT[index].into(),
            (Language::PortugueseBrazil, false) => BRAZILIAN_PORTUGUESE[index].into(),
            _ => NaiveDate::from_ymd_opt(2024, 1, 7 + weekday)
                .expect("validated Gregorian weekday")
                .format(if abbreviated { "%a" } else { "%A" })
                .to_string(),
        }
    }

    pub(crate) fn format_time(&self, time: NaiveTime, long: bool) -> String {
        if long
            && let Some(clock) = self
                .overrides
                .as_ref()
                .and_then(|settings| settings.clock.as_ref())
        {
            if let Some(text) = clock.format_picture(time) {
                return text;
            }
            let hour = if clock.twenty_four_hour {
                time.hour()
            } else {
                time.hour12().1
            };
            let hour_width = if clock.leading_zero { 2 } else { 1 };
            let sep = self.time_separator();
            let time_text = format!(
                "{hour:0hour_width$}{sep}{:02}{sep}{:02}",
                time.minute(),
                time.second()
            );
            let marker = self.clock_designator(time.hour() >= 12);
            return if clock.twenty_four_hour || marker.is_empty() {
                time_text
            } else if clock.marker_first {
                format!("{marker} {time_text}")
            } else {
                format!("{time_text} {marker}")
            };
        }
        if long && (self.chinese_twelve_hour_clock() || self.language == Language::Korean) {
            let (afternoon, hour) = time.hour12();
            let marker = self.clock_designator(afternoon);
            let gap = if self.language == Language::Korean {
                " "
            } else {
                ""
            };
            return format!(
                "{marker}{gap}{hour}:{:02}:{:02}",
                time.minute(),
                time.second()
            );
        }
        let pattern = match (self.effective_date_order(), long) {
            (_, false) => "%H:%M",
            (DateOrder::MonthDayYear, true) => "%-I:%M:%S %p",
            (_, true) if cfg!(target_os = "macos") && self.language == Language::Japanese => {
                "%-H:%M:%S"
            }
            _ => "%H:%M:%S",
        };
        time.format(pattern)
            .to_string()
            .replace(':', self.time_separator())
    }

    pub(crate) fn date_separator(&self) -> &str {
        self.overrides.as_ref().map_or_else(
            || {
                match (self.language, self.effective_date_order()) {
                    (Language::German | Language::Korean | Language::Turkish, _) => ".",
                    (Language::Dutch | Language::Swedish, _)
                    | (Language::French, DateOrder::YearMonthDay) => "-",
                    _ => "/",
                }
            },
            |settings| settings.date_separator.as_str(),
        )
    }

    pub(crate) fn time_separator(&self) -> &str {
        self.overrides
            .as_ref()
            .map_or(":", |settings| settings.time_separator.as_str())
    }

    pub(crate) fn parse_clock_picture(&self, input: &str) -> Option<NaiveTime> {
        self.overrides.as_ref()?.clock.as_ref()?.parse_picture(input)
    }

    pub(crate) fn format_medium_time(&self, time: NaiveTime) -> String {
        let (afternoon, hour) = time.hour12();
        let marker = self
            .overrides
            .as_ref()
            .and_then(|settings| settings.clock.as_ref())
            .map(|clock| clock.designators[usize::from(afternoon)].as_str())
            .filter(|marker| !marker.is_empty())
            .unwrap_or(match (self.language, afternoon) {
                (Language::Arabic, _) => ARABIC_MERIDIEM[usize::from(afternoon)],
                (Language::Japanese, false) => "午前",
                (Language::Japanese, true) => "午後",
                (Language::Chinese(_), false) => "上午",
                (Language::Chinese(_), true) => "下午",
                (Language::Dutch, false) => "a.m.",
                (Language::Dutch, true) => "p.m.",
                (Language::Korean, false) => "오전",
                (Language::Korean, true) => "오후",
                (Language::Turkish, false) => "ÖÖ",
                (Language::Turkish, true) => "ÖS",
                (_, false) => "AM",
                (_, true) => "PM",
            });
        let width = if self.language == Language::Japanese { 2 } else { 1 };
        let separator = self.time_separator();
        let minute = time.minute();
        if self.is_chinese() && self.overrides.is_none() {
            return format!("{marker}{hour}{separator}{minute:02}");
        }
        if self.language == Language::Korean && self.overrides.is_none() {
            return format!("{marker} {hour}{separator}{minute:02}");
        }
        format!("{hour:0width$}{separator}{minute:02} {marker}")
    }

    pub(crate) fn clock_designator(&self, afternoon: bool) -> &str {
        if let Some(settings) = &self.overrides
            && let Some(clock) = &settings.clock
        {
            &clock.designators[usize::from(afternoon)]
        } else if self.language == Language::Japanese {
            if afternoon { "午後" } else { "午前" }
        } else if self.language == Language::Dutch {
            if afternoon { "p.m." } else { "a.m." }
        } else if self.language == Language::Arabic {
            ARABIC_MERIDIEM[usize::from(afternoon)]
        } else if self.language == Language::Turkish {
            if afternoon { "ÖS" } else { "ÖÖ" }
        } else if self.language == Language::Korean {
            if afternoon { "오후" } else { "오전" }
        } else if self.is_chinese() {
            if afternoon { "下午" } else { "上午" }
        } else if matches!(self.effective_date_order(), DateOrder::MonthDayYear) {
            if afternoon { "PM" } else { "AM" }
        } else {
            ""
        }
    }

    pub(crate) fn uses_korean_date_syntax(&self) -> bool {
        self.language == Language::Korean && self.hijri.is_none()
    }

    pub(crate) fn uses_japanese_era_pictures(&self) -> bool {
        self.language == Language::Japanese && self.hijri.is_none()
    }

    pub(crate) fn is_chinese(&self) -> bool {
        matches!(self.language, Language::Chinese(_))
    }

    fn chinese_twelve_hour_clock(&self) -> bool {
        matches!(self.language, Language::Chinese(chinese) if chinese.twelve_hour_clock)
    }

    pub(crate) fn date_connective(&self, text: &str) -> bool {
        matches!(self.language, Language::PortugueseBrazil | Language::Spanish)
            && text.eq_ignore_ascii_case("de")
    }

    pub(crate) fn currency_digits(&self) -> u32 {
        if let Some(settings) = &self.overrides {
            return settings.currency_digits;
        }
        if matches!(self.language, Language::Japanese | Language::Korean | Language::Persian) {
            0
        } else {
            2
        }
    }

    pub(crate) fn number_digits(&self) -> u32 {
        self.overrides.as_ref().map_or(2, |settings| settings.number_digits)
    }

    pub(crate) fn number_leading_zero(&self) -> bool {
        self.overrides.as_ref().is_none_or(|settings| settings.number_leading_zero)
    }

    pub(crate) fn number_negative_sign(&self) -> &str {
        if let Some(settings) = &self.overrides
            && !settings.negative_sign.is_empty()
        {
            return &settings.negative_sign;
        }
        if self.language == Language::Swedish { "−" } else { "-" }
    }

    pub(crate) fn number_decimal_separator(&self) -> &str {
        &self.separators(false).decimal
    }

    fn separators(&self, currency: bool) -> &Separators {
        match &self.overrides {
            Some(settings) if currency => &settings.money,
            Some(settings) => &settings.number,
            None => &self.number,
        }
    }

    fn swiss_german(&self) -> bool {
        self.language == Language::German && self.currency_symbols.first() == Some(&"CHF")
    }

    #[cfg(windows)]
    pub(crate) fn windows_worksheet_international(index: i32) -> Option<Value> {
        windows::worksheet_international(index)
    }

    pub(crate) fn worksheet_international(&self, index: i32) -> Option<Value> {
        let text = |character: char| Value::Text(character.to_string());
        let number = self.separators(false);
        Some(match index {
            3 => Value::Text(number.decimal.to_string()),
            4 => Value::Text(number.group.as_deref().unwrap_or_default().to_owned()),
            5 | 14 => text(if number.decimal == "," {
                if index == 14 { '\\' } else { ';' }
            } else {
                ','
            }),
            6..=9 => {
                let letters = match self.language {
                    Language::German => ['Z', 'S'],
                    Language::French => ['L', 'C'],
                    Language::Spanish => ['F', 'C'],
                    _ => ['R', 'C'],
                };
                let letter = letters[((index - 6) % 2) as usize];
                text(if index < 8 { letter } else { letter.to_ascii_lowercase() })
            }
            15 => text(';'),
            17 => Value::Text(self.date_separator().into()),
            18 => Value::Text(self.time_separator().into()),
            25 => Value::Text(self.overrides.as_ref().map_or_else(
                || self.currency_symbols.first().copied().unwrap_or_default(),
                |settings| settings.currency_symbol.as_str(),
            ).to_owned()),
            27 => Value::Long(self.currency_digits() as i32),
            28 => Value::Long(self.negative_currency_style()),
            29 => Value::Long(self.number_digits() as i32),
            30 | 31 => Value::Long(3),
            32 => Value::Long(match self.effective_date_order() {
                DateOrder::MonthDayYear => 0, DateOrder::DayMonthYear => 1, DateOrder::YearMonthDay => 2,
            }),
            33 => Value::Boolean(
                self.overrides
                    .as_ref()
                    .and_then(|settings| settings.clock.as_ref())
                    .map_or(
                        !self.chinese_twelve_hour_clock()
                            && !matches!(
                                self.language,
                                Language::English | Language::Japanese | Language::Korean
                            ),
                        |clock| clock.twenty_four_hour,
                    ),
            ),
            36 | 37 => {
                let money = self.format_worksheet_currency("1");
                let (left, right) = money.split_once('1')?;
                Value::Boolean(if index == 37 { !left.trim().is_empty() }
                    else { left.ends_with(char::is_whitespace) || right.starts_with(char::is_whitespace) })
            }
            38 => Value::Boolean(self.negative_currency_style() != 0),
            39 => Value::Boolean(self.currency_digits() > 0),
            40 => Value::Boolean(self.number_leading_zero()),
            41..=43 => {
                let sample = NaiveDate::from_ymd_opt(2004, 1, 2)?;
                let rendered = self.format_date(sample, false).ok()?;
                Value::Boolean(rendered.contains(match index { 41 => "01", 42 => "02", _ => "2004" }))
            }
            44 => Value::Boolean(matches!(self.effective_date_order(), DateOrder::MonthDayYear)),
            45 => Value::Boolean(
                self.overrides
                    .as_ref()
                    .and_then(|settings| settings.clock.as_ref())
                    .map_or(
                        !self.chinese_twelve_hour_clock()
                            && !matches!(self.language, Language::English | Language::Korean),
                        |clock| clock.leading_zero,
                    ),
            ),
            _ => return None,
        })
    }

    fn negative_currency_style(&self) -> i32 {
        let amount = self.format_worksheet_currency("-1");
        if amount.starts_with('(') { 0 }
        else if amount.starts_with(self.number_negative_sign()) { 1 }
        else if amount.ends_with(self.number_negative_sign()) { 3 }
        else { 2 }
    }

    pub(crate) fn format_worksheet_currency(&self, number: &str) -> String {
        if self.overrides.as_ref().is_some_and(|settings| settings.currency_negative.is_some()) {
            return self.format_number_with_sign(number, NumberStyle::Currency, true, None, true);
        }
        let parentheses = self.language == Language::English && self.currency_symbols == ["$"];
        self.format_number(number, NumberStyle::Currency, true, parentheses, true)
    }

    pub(crate) fn format_number(
        &self,
        rendered: &str,
        style: NumberStyle,
        leading: bool,
        parentheses: bool,
        grouping: bool,
    ) -> String {
        self.format_number_with_sign(rendered, style, leading, Some(parentheses), grouping)
    }

    pub(crate) fn format_number_with_sign(
        &self,
        rendered: &str,
        style: NumberStyle,
        leading: bool,
        parentheses: Option<bool>,
        grouping: bool,
    ) -> String {
        // limit-ok: formatted numeric components bounded by fixed numeric width + MAX_TEXT_BYTES
        let (negative, magnitude) = rendered
            .strip_prefix('-')
            .map_or((false, rendered), |text| (true, text));
        let (whole, fraction) = magnitude.split_once('.').unwrap_or((magnitude, ""));
        let currency = matches!(style, NumberStyle::Currency);
        let separators = self.separators(currency);
        if let Some(settings) = &self.overrides {
            let signed = negative && parentheses != Some(true);
            if matches!(style, NumberStyle::Percent)
                && let Some(affixes) = &settings.percent_affixes
            {
                let (prefix, suffix) = &affixes[usize::from(signed)];
                let mut output = String::with_capacity(rendered.len() + prefix.len() + suffix.len() + 2);
                if negative && !signed {
                    output.push('(');
                }
                output.push_str(prefix);
                write_number_magnitude(&mut output, whole, fraction, separators, leading, grouping);
                output.push_str(suffix);
                if negative && !signed {
                    output.push(')');
                }
                return output;
            }
            let pattern = match style {
                NumberStyle::Percent if signed => settings.percent_negative.and_then(|index| {
                    ["-n %", "-n%", "-%n", "%-n", "%n-", "n-%", "n%-", "-% n",
                        "n %-", "% n-", "% -n", "n- %"].get(index).copied()
                }),
                NumberStyle::Percent => settings.percent_positive.and_then(|index| {
                    ["n %", "n%", "%n", "% n"].get(index).copied()
                }),
                _ if !negative || parentheses.is_some() => None,
                NumberStyle::Currency => settings.currency_negative.and_then(|index| {
                    ["($n)", "-$n", "$-n", "$n-", "(n$)", "-n$", "n-$", "n$-",
                        "-n $", "-$ n", "n $-", "$ n-", "$ -n", "n- $", "($ n)", "(n $)", "$- n"]
                        .get(index).copied()
                }),
                NumberStyle::Number => settings.number_negative.and_then(|index| {
                    ["(n)", "-n", "- n", "n-", "n -"].get(index).copied()
                }),
            };
            if let Some(pattern) = pattern {
                let mut output = String::with_capacity(rendered.len() + settings.currency_symbol.len() + 8);
                if negative && !signed {
                    output.push('(');
                }
                for character in pattern.chars() {
                    match character {
                        'n' => write_number_magnitude(&mut output, whole, fraction, separators, leading, grouping),
                        '$' => output.push_str(&settings.currency_symbol),
                        '%' => output.push_str(&settings.percent_symbol),
                        '-' => output.push_str(self.number_negative_sign()),
                        literal => output.push(literal),
                    }
                }
                if negative && !signed {
                    output.push(')');
                }
                return output;
            }
        }
        let parentheses = parentheses.unwrap_or(false);
        let swiss_money = currency && self.swiss_german() && self.overrides.is_none();
        let dutch_money = currency && self.language == Language::Dutch && self.overrides.is_none();
        let sign_after_symbol = (swiss_money || dutch_money) && negative && !parentheses;
        let (symbol, suffix, space) = self.overrides.as_ref().map_or_else(
            || {
                let suffix = self.number.decimal == ","
                    && !matches!(
                        self.language,
                        Language::Dutch | Language::PortugueseBrazil | Language::Turkish
                    );
                let space = match (self.language, suffix) {
                    (Language::German, false) if swiss_money && !sign_after_symbol => Some('\u{a0}'),
                    (Language::French | Language::Swedish, true)
                    | (Language::Dutch | Language::PortugueseBrazil, false) => {
                        Some('\u{a0}')
                    }
                    (_, true) => Some(' '),
                    _ => None,
                };
                (self.currency_symbols.first().copied(), suffix, space)
            },
            |settings| {
                (
                    Some(settings.currency_symbol.as_str()),
                    settings.currency_suffix,
                    settings.currency_space,
                )
            },
        );
        let symbol = symbol.filter(|_| currency);
        let percent = matches!(style, NumberStyle::Percent);
        let percent_prefix =
            percent && self.language == Language::Turkish && self.overrides.is_none();
        let mut output = String::with_capacity(rendered.len() + 8);
        if negative && !sign_after_symbol {
            output.push_str(if parentheses { "(" } else { self.number_negative_sign() });
        }
        if percent_prefix {
            output.push('%');
        }
        if let Some(symbol) = symbol.filter(|_| !suffix) {
            output.push_str(symbol);
            output.extend(space);
            if sign_after_symbol {
                output.push('-');
            }
        }
        write_number_magnitude(&mut output, whole, fraction, separators, leading, grouping);
        if let Some(symbol) = symbol.filter(|_| suffix) {
            output.extend(space);
            output.push_str(symbol);
        }
        if percent && !percent_prefix {
            if matches!(self.language, Language::French | Language::Swedish) {
                output.push('\u{a0}');
            }
            output.push('%');
        }
        if negative && parentheses {
            output.push(')');
        }
        output
    }

    pub(crate) fn number_group_separator(&self, remaining_digits: usize) -> Option<&str> {
        let separators = self.separators(false);
        separators
            .group
            .as_deref()
            .filter(|_| separators.boundary(remaining_digits))
    }

    pub(crate) fn week_defaults(&self) -> (u32, u32) {
        if let Some(rules) = self
            .overrides
            .as_ref()
            .and_then(|settings| settings.week_rules)
        {
            return rules;
        }
        if self.is_chinese() || self.language == Language::PortugueseBrazil {
            return (0, 1);
        }
        if self.language == Language::Turkish {
            return (1, 1);
        }
        if self.language == Language::Swedish {
            return (1, 4);
        }
        match self.effective_date_order() {
            DateOrder::DayMonthYear => (1, 4),
            _ => (0, 1),
        }
    }

    pub(crate) fn from_system_locale(locale: Option<&Locale>) -> Self {
        let regional = Self::from_locale(locale);
        #[cfg(windows)]
        let regional = if let Some(overrides) = windows::conventions(None) {
            Self {
                overrides: Some(overrides),
                ..regional
            }
        } else {
            regional
        };
        regional
    }

    pub(crate) fn from_locale(locale: Option<&Locale>) -> Self {
        let language = locale.map(|locale| locale.id.language.as_str());
        let region = locale
            .and_then(|locale| locale.id.region.as_ref())
            .map(|r| r.as_str());
        let script = locale
            .and_then(|locale| locale.id.script.as_ref())
            .map(|s| s.as_str());
        match (language, region) {
            (Some("ja"), _) => Self {
                language: Language::Japanese,
                date_order: DateOrder::YearMonthDay,
                number: Separators::preset(".", ","),
                currency_symbols: &["¥", "￥"],
                overrides: None,
                hijri: None,
            },
            (Some("en"), Some("GB")) => Self {
                language: Language::English,
                date_order: DateOrder::DayMonthYear,
                number: Separators::preset(".", ","),
                currency_symbols: &["£"],
                overrides: None,
                hijri: None,
            },
            (Some("de"), Some("DE") | None) => Self {
                language: Language::German,
                date_order: DateOrder::DayMonthYear,
                number: Separators::preset(",", "."),
                currency_symbols: &["€"],
                overrides: None,
                hijri: None,
            },
            (Some("fr"), Some("FR") | None) => Self {
                language: Language::French,
                date_order: DateOrder::DayMonthYear,
                number: Separators::preset(",", "\u{202f}"),
                currency_symbols: &["€"],
                overrides: None,
                hijri: None,
            },
            (Some("pt"), Some("BR") | None) => Self {
                language: Language::PortugueseBrazil,
                date_order: DateOrder::DayMonthYear,
                number: Separators::preset(",", "."),
                currency_symbols: &["R$"],
                overrides: None,
                hijri: None,
            },
            _ => {
                #[cfg(windows)]
                // Explicit Swedish profiles use the portable minus sign. The
                // system profile still honors the user's Windows overrides.
                let overrides = windows::conventions(locale).map(|mut profile| {
                    if matches!((language, region), (Some("sv"), Some("SE") | None)) {
                        profile.negative_sign = "−".into();
                    }
                    profile
                });
                #[cfg(not(any(windows, target_os = "macos")))]
                let overrides: Option<LocaleConventions> = None;
                let (language, date_order, decimal, group, currency_symbols): (
                    _,
                    _,
                    _,
                    _,
                    &'static [&'static str],
                ) = match (language, region) {
                    (Some("zh"), _) => {
                        let traditional = script
                            .map_or(matches!(region, Some("TW" | "HK" | "MO")), |script| {
                                script.eq_ignore_ascii_case("Hant")
                            });
                        let (date_order, short_date, currency_symbols): (
                            _,
                            _,
                            &'static [&'static str],
                        ) = match region {
                            Some("HK") => (
                                DateOrder::DayMonthYear,
                                if traditional {
                                    "%-d/%-m/%Y"
                                } else {
                                    "%-d/%-m/%y"
                                },
                                &["HK$", "HKD"],
                            ),
                            Some("MO") => (
                                DateOrder::DayMonthYear,
                                if traditional {
                                    "%-d/%-m/%Y"
                                } else {
                                    "%-d/%-m/%y"
                                },
                                &["MOP$", "MOP"],
                            ),
                            Some("SG") => (DateOrder::DayMonthYear, "%d/%m/%y", &["$", "SGD"]),
                            Some("MY") if !traditional => {
                                (DateOrder::DayMonthYear, "%-d/%m/%y", &["RM", "MYR"])
                            }
                            Some("MY") => (DateOrder::YearMonthDay, "%Y/%-m/%-d", &["MYR", "RM"]),
                            Some("TW") | None if traditional || region.is_some() => {
                                (DateOrder::YearMonthDay, "%Y/%-m/%-d", &["$", "NT$", "TWD"])
                            }
                            _ => (DateOrder::YearMonthDay, "%Y/%-m/%-d", &["¥", "￥", "CNY"]),
                        };
                        let chinese = ChineseLocale {
                            traditional,
                            short_date,
                            twelve_hour_clock: matches!(
                                region,
                                Some("TW" | "HK" | "MO" | "SG" | "MY")
                            ) || region.is_none() && traditional,
                        };
                        (
                            Language::Chinese(chinese),
                            date_order,
                            ".",
                            ",",
                            currency_symbols,
                        )
                    }
                    (Some("de"), Some("CH" | "LI")) => (
                        Language::German,
                        DateOrder::DayMonthYear,
                        ".",
                        "'",
                        &["CHF"],
                    ),
                    (Some("fr"), Some("CA")) => (
                        Language::French,
                        DateOrder::YearMonthDay,
                        ",",
                        "\u{a0}",
                        &["$", "$ CA", "CAD"],
                    ),
                    (Some("nl"), Some("NL") | None) => (
                        Language::Dutch,
                        DateOrder::DayMonthYear,
                        ",",
                        ".",
                        &["€", "EUR"],
                    ),
                    (Some("it"), Some("IT") | None) => (
                        Language::Italian,
                        DateOrder::DayMonthYear,
                        ",",
                        ".",
                        &["€", "EUR"],
                    ),
                    (Some("ko"), _) => (
                        Language::Korean,
                        DateOrder::YearMonthDay,
                        ".",
                        ",",
                        &["₩", "원", "KRW"],
                    ),
                    (Some("es"), Some("ES") | None) => (
                        Language::Spanish,
                        DateOrder::DayMonthYear,
                        ",",
                        ".",
                        &["€", "EUR"],
                    ),
                    (Some("sv"), Some("SE") | None) => (
                        Language::Swedish,
                        DateOrder::YearMonthDay,
                        ",",
                        "\u{a0}",
                        &["kr", "SEK"],
                    ),
                    (Some("tr"), Some("TR") | None) => (
                        Language::Turkish,
                        DateOrder::DayMonthYear,
                        ",",
                        ".",
                        &["₺", "TRY", "TL"],
                    ),
                    (Some("ar"), Some("SA")) => (
                        Language::Arabic,
                        DateOrder::DayMonthYear,
                        "٫",
                        "٬",
                        &["ر.س.‏", "ر.س.", "⃁", "SAR"],
                    ),
                    (Some("ar"), _) => {
                        (Language::Arabic, DateOrder::DayMonthYear, ".", ",", &["$"])
                    }
                    (Some("fa"), _) => (
                        Language::Persian,
                        DateOrder::YearMonthDay,
                        "٫",
                        "٬",
                        &["ریال", "IRR"],
                    ),
                    _ => (Language::English, DateOrder::MonthDayYear, ".", ",", &["$"]),
                };
                #[cfg(target_os = "macos")]
                let overrides = locale
                    .filter(|_| language == Language::English)
                    .filter(|locale| {
                        locale.id.language.as_str() != "en" || !matches!(region, None | Some("US"))
                    })
                    .and_then(macos::conventions);
                Self {
                    language,
                    date_order,
                    number: Separators::preset(decimal, group),
                    currency_symbols,
                    overrides,
                    hijri: None,
                }
            }
        }
    }

    fn normalize_coercion_number<'a>(
        &self,
        text: &'a str,
        currency_first: bool,
    ) -> Result<Cow<'a, str>, Fault> {
        self.normalize_number(text, currency_first)
            .or_else(|_| self.normalize_number(text, !currency_first))
    }

    fn normalize_number<'a>(&self, text: &'a str, currency: bool) -> Result<Cow<'a, str>, Fault> {
        // limit-ok: input numeric text bounded by VBA string MAX_TEXT_BYTES
        let mut number = text.trim();
        let layout = self.overrides.as_ref().and_then(|settings| {
            if currency { settings.currency_negative } else { settings.number_negative }
        });
        let (negative_parentheses, unwrapped) = if currency || layout == Some(0) {
            number
                .strip_prefix('(')
                .and_then(|tail| tail.strip_suffix(')'))
                .map_or((false, number), |body| (true, body.trim()))
        } else {
            (false, number)
        };
        number = unwrapped;
        let strip_minus = |text: &'a str| {
            text.strip_prefix('-').or_else(|| text.strip_prefix(self.number_negative_sign()))
        };
        if negative_parentheses && (strip_minus(number).is_some() || number.starts_with('+')) {
            return Err(MISMATCH);
        }
        let mut sign = if let Some(rest) = strip_minus(number) {
            number = rest.trim_start();
            "-"
        } else if let Some(rest) = number.strip_prefix('+') {
            number = rest.trim_start();
            "+"
        } else if negative_parentheses {
            "-"
        } else {
            ""
        };
        // A locale can put the sign outside the entire amount, or between
        // the digits and a trailing currency symbol. Only consume it once.
        let trailing = if currency {
            matches!(layout, Some(3 | 7 | 10 | 11))
        } else {
            matches!(layout, Some(3 | 4))
        };
        if trailing && let Some(rest) = number.strip_suffix(self.number_negative_sign()) {
            if !sign.is_empty() {
                return Err(MISMATCH);
            }
            sign = "-";
            number = rest.trim_end();
        }
        if currency {
            let strip = |symbol: &str| {
                number
                    .strip_prefix(symbol)
                    .or_else(|| number.strip_suffix(symbol))
            };
            let magnitude = match &self.overrides {
                Some(settings) => strip(&settings.currency_symbol),
                None => self.currency_symbols.iter().find_map(|symbol| strip(symbol)),
            };
            if let Some(magnitude) = magnitude {
                number = magnitude.trim();
                if matches!(layout, Some(6 | 13))
                    && let Some(rest) = number.strip_suffix(self.number_negative_sign())
                {
                    if !sign.is_empty() {
                        return Err(MISMATCH);
                    }
                    sign = "-";
                    number = rest.trim_end();
                }
                let signed = strip_minus(number).map(|rest| ("-", rest))
                    .or_else(|| number.strip_prefix('+').map(|rest| ("+", rest)));
                if let Some((prefix, rest)) = signed {
                    if !sign.is_empty() {
                        return Err(MISMATCH);
                    }
                    sign = prefix;
                    number = rest.trim_start();
                }
            }
        }
        let local = self.normalize_local_digits(number, false);
        let normalized_digits = matches!(local, Cow::Owned(_));
        let separators = self.separators(currency);
        let (mantissa, exponent) = match separators.exponent_index(&local) {
            Some(index) => {
                let exponent = local[index + 1..].trim();
                let (sign, digits) = if let Some(digits) = exponent.strip_prefix('-') {
                    ("-", digits.trim_start())
                } else if let Some(digits) = exponent.strip_prefix('+') {
                    ("+", digits.trim_start())
                } else {
                    ("", exponent)
                };
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(MISMATCH);
                }
                (local[..index].trim_end(), Some((index, sign, digits)))
            }
            None => (local.as_ref(), None),
        };
        let (whole, fraction) = mantissa
            .split_once(separators.decimal.as_ref())
            .map_or((mantissa, None), |(whole, fraction)| {
                (whole, Some(fraction))
            });
        let aliases: &[char] = if self.language == Language::French {
            &['\u{a0}']
        } else if self.swiss_german() {
            &['\'', '\u{2019}']
        } else {
            &[]
        };
        let mut group = separators.group.as_deref();
        let whole = if whole.contains(aliases) {
            let canonical = group.get_or_insert(if self.language == Language::French {
                "\u{a0}"
            } else {
                "'"
            });
            let mut normalized = String::with_capacity(whole.len());
            for chunk in whole.split_inclusive(*canonical) {
                if let Some(digits) = chunk.strip_suffix(*canonical) {
                    normalized.push_str(&digits.replace(aliases, canonical));
                    normalized.push_str(canonical);
                } else {
                    normalized.push_str(&chunk.replace(aliases, canonical));
                }
            }
            Cow::Owned(normalized)
        } else {
            Cow::Borrowed(whole)
        };
        let fraction_text = fraction.unwrap_or_default();
        let group = group.filter(|separator| whole.contains(separator));
        // Validate the regional decimal syntax before any destination-specific rounding.
        // Rust's float parser accepts nonnumeric inputs such as "NaN" and "infinity".
        let valid_whole = if let Some(group) = group {
            separators.valid_groups(&whole, group)
        } else {
            whole.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !valid_whole
            || whole.is_empty() && fraction_text.is_empty()
            || !fraction_text.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(MISMATCH);
        }
        if group.is_none()
            && !normalized_digits
            && separators.decimal == "."
            && number == text.trim()
            && exponent.is_none_or(|(index, sign, digits)| {
                mantissa.len() == index
                    && local.as_bytes()[index].eq_ignore_ascii_case(&b'e')
                    && local.len() - index - 1 == sign.len() + digits.len()
            })
            && sign.is_empty()
        {
            return Ok(Cow::Borrowed(number));
        }
        let mut canonical = String::with_capacity(text.len() + 1);
        canonical.push_str(sign);
        if let Some(group) = group {
            canonical.extend(whole.split(group));
        } else {
            canonical.push_str(&whole);
        }
        if let Some(fraction) = fraction {
            canonical.push('.');
            canonical.push_str(fraction);
        }
        if let Some((_, sign, digits)) = exponent {
            canonical.push('E');
            canonical.push_str(sign);
            canonical.push_str(digits);
        }
        Ok(Cow::Owned(canonical))
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, NaiveTime};

    use crate::{syntax::Type, value::Value};

    use super::{
        ClockConventions, DateOrder, DigitGrouping, LocaleConventions, NumberStyle, Regional,
        Separators, write_number_magnitude,
    };

    #[test]
    fn compact_clock_pictures_round_trip_without_stealing_the_next_field() {
        let mut clock = ClockConventions {
            picture: "Hmmss".into(),
            twenty_four_hour: true,
            leading_zero: false,
            marker_first: false,
            designators: ["AM".into(), "PM".into()],
        };
        for hour in [0, 1, 9, 12, 23] {
            let time = NaiveTime::from_hms_opt(hour, 23, 45).unwrap();
            let text = clock.format_picture(time).unwrap();
            assert_eq!(clock.parse_picture(&text), Some(time));
        }
        assert_eq!(clock.parse_picture("97545"), None);
        assert_eq!(clock.parse_picture("240000"), None);
        clock.picture = "tt hmmss".into();
        assert_eq!(clock.parse_picture("PM 91234"), NaiveTime::from_hms_opt(21, 12, 34));
        clock.picture = "HHmmss".into();
        assert_eq!(clock.parse_picture("91234"), None);
    }

    #[test]
    fn arabic_hijri_pictures_and_time_input_use_local_day_periods() {
        let locale = "ar-SA".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        regional.hijri = Some(0);
        let serial = crate::date::parse("2024-02-09 16:05:06").unwrap();
        let picture = crate::date::DatePicture::parse("ddd dddd h:nn AMPM").unwrap();
        assert_eq!(
            picture.format(serial, &regional, 0, 1).unwrap(),
            "جمعة الجمعة 4:05 م"
        );
        let explicit = crate::date::DatePicture::parse("h:nn AM/PM").unwrap();
        assert_eq!(
            explicit.format(serial, &regional, 0, 1).unwrap(),
            "4:05 PM"
        );
        assert_eq!(crate::date::format_medium_time(serial, &regional), "4:05 م");
        assert_eq!(
            crate::date::parse_localized("٤:٠٥:٠٦ م", &regional),
            crate::date::parse("16:05:06")
        );
        assert_eq!(
            crate::date::parse_localized("١٢:٠٥ ص", &regional),
            crate::date::parse("00:05")
        );
    }

    #[test]
    fn spanish_spain_fallback_localizes_pictures_and_accepts_formatted_date_and_currency() {
        let spanish = "es-ES".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&spanish));
        regional.overrides = None;
        let day = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        let long = regional.format_date(day, true).unwrap();
        assert_eq!(long, "miércoles, 18 de septiembre de 2024");
        let serial = crate::date::parse_localized("18 de septiembre de 2024", &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd dd/mmm/yyyy")
                .unwrap()
                .format(serial, &regional, 0, 1)
                .unwrap(),
            "mié 18/sept/2024",
        );
        assert_eq!(regional.format_medium_date_parts(2024, 9, 18, false), "18-sept-24");
        let value = regional
            .prepare_conversion(Value::Text("1.234,50 €".into()), &Type::Currency)
            .unwrap()
            .convert(&Type::Currency)
            .unwrap();
        assert_eq!(value, Value::Currency(12_345_000));
    }

    #[test]
    fn swiss_german_fallback_round_trips_regional_dates_and_currency() {
        let locale = "de-CH".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let date = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        assert_eq!(regional.format_date(date, false).unwrap(), "18.09.2024");
        assert_eq!(regional.format_date(date, true).unwrap(), "Mittwoch, 18. September 2024");
        assert_eq!(regional.week_defaults(), (1, 4));
        for (rendered, expected, amount) in [
            ("1234.50", "CHF\u{a0}1'234.50", 12_345_000),
            ("-1234.50", "CHF-1'234.50", -12_345_000),
        ] {
            let money = regional.format_number(rendered, NumberStyle::Currency, true, false, true);
            assert_eq!(money, expected);
            let value = regional.prepare_conversion(Value::Text(money.replace('\'', "’")), &Type::Currency)
                .unwrap().convert(&Type::Currency).unwrap();
            assert_eq!(value, Value::Currency(amount));
        }
        assert!(regional.prepare_conversion(Value::Text("-CHF-1.00".into()), &Type::Currency).is_err());
    }

    #[test]
    fn french_canadian_fallback_keeps_iso_dates_and_currency_precision() {
        let locale = "fr-CA".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let date = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        let short = regional.format_date(date, false).unwrap();
        assert_eq!(short, "2024-09-18");
        assert_eq!(regional.format_date(date, true).unwrap(), "mercredi 18 septembre 2024");
        let serial = crate::date::parse_localized(&short, &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd yyyy/mm/dd")
                .unwrap()
                .format(serial, &regional, 0, 1)
                .unwrap(),
            "mer. 2024-09-18",
        );
        assert_eq!(regional.currency_digits(), 2);
        let money = regional.format_number("1234.50", NumberStyle::Currency, true, false, true);
        assert_eq!(money, "1\u{a0}234,50\u{a0}$");
        let value = regional.prepare_conversion(Value::Text(money), &Type::Currency).unwrap()
            .convert(&Type::Currency).unwrap();
        assert_eq!(value, Value::Currency(12_345_000));
    }

    #[test]
    fn italian_fallback_localizes_vba_dates_and_currency() {
        let locale = "it-IT".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let day = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        assert_eq!(regional.format_date(day, true).unwrap(), "mercoledì 18 settembre 2024");
        assert_eq!(regional.format_date(day, false).unwrap(), "18/09/2024");
        let serial = crate::date::parse_localized("18 SETTEMBRE 2024", &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd dd/mmm/yyyy")
                .unwrap()
                .format(serial, &regional, 0, 1)
                .unwrap(),
            "mer 18/set/2024",
        );
        let text = regional.format_number("1234.50", NumberStyle::Currency, true, false, true);
        assert_eq!(text, "1.234,50 €");
        assert_eq!(
            regional.prepare_conversion(Value::Text(text), &Type::Currency)
                .unwrap().convert(&Type::Currency).unwrap(),
            Value::Currency(12_345_000),
        );
        assert_eq!(regional.week_defaults(), (1, 4));
    }

    #[test]
    fn dutch_fallback_formats_and_parses_dates_and_money() {
        let locale = "nl-NL".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let day = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        assert_eq!(regional.format_date(day, true).unwrap(), "woensdag 18 september 2024");
        assert_eq!(regional.format_date(day, false).unwrap(), "18-09-2024");
        assert_eq!(regional.format_medium_date_parts(2024, 9, 18, false), "18 sep 2024");
        let serial = crate::date::parse_localized("18 SEPTEMBER 2024", &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd dd/mmm/yyyy").unwrap()
                .format(serial, &regional, 0, 1).unwrap(),
            "wo 18-sep-2024",
        );
        let text = regional.format_worksheet_currency("-1234.50");
        assert_eq!(text, "€\u{a0}-1.234,50");
        assert_eq!(
            regional.prepare_conversion(Value::Text(text), &Type::Currency)
                .unwrap().convert(&Type::Currency).unwrap(),
            Value::Currency(-12_345_000),
        );
        assert_eq!(regional.negative_currency_style(), 2);
        assert_eq!(regional.week_defaults(), (1, 4));
    }

    #[test]
    fn swedish_fallback_formats_and_parses_calendar_and_currency() {
        let locale = "sv-SE".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let day = NaiveDate::from_ymd_opt(2024, 9, 18).unwrap();
        assert_eq!(regional.format_date(day, true).unwrap(), "onsdag 18 september 2024");
        assert_eq!(regional.format_date(day, false).unwrap(), "2024-09-18");
        assert_eq!(regional.format_medium_date_parts(2024, 9, 18, false), "18 sep. 2024");
        let serial = crate::date::parse_localized("18 SEPTEMBER 2024", &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd dd/mmm/yyyy").unwrap()
                .format(serial, &regional, 1, 4).unwrap(),
            "ons 18-sep.-2024",
        );
        let text = regional.format_worksheet_currency("-1234.50");
        assert_eq!(regional.worksheet_international(28), Some(Value::Long(1)));
        assert_eq!(text, "−1\u{a0}234,50\u{a0}kr");
        assert_eq!(
            regional.prepare_conversion(Value::Text(text), &Type::Currency)
                .unwrap().convert(&Type::Currency).unwrap(),
            Value::Currency(-12_345_000),
        );
        assert_eq!(regional.week_defaults(), (1, 4));
    }

    #[test]
    fn chinese_fallback_uses_regional_months_weekdays_and_clocks() {
        let date = NaiveDate::from_ymd_opt(2024, 2, 9).unwrap();
        for (id, short, weekday, month, clock, currency) in [
            ("zh-CN", "2024/2/9", "周五", "二月", "16:05:06", "¥"),
            ("zh-TW", "2024/2/9", "週五", "2月", "下午4:05:06", "$"),
            ("zh-Hant", "2024/2/9", "週五", "2月", "下午4:05:06", "$"),
            ("zh-HK", "9/2/2024", "週五", "2月", "下午4:05:06", "HK$"),
            (
                "zh-Hans-MO",
                "9/2/24",
                "周五",
                "二月",
                "下午4:05:06",
                "MOP$",
            ),
            ("zh-SG", "09/02/24", "周五", "二月", "下午4:05:06", "$"),
            ("zh-MY", "9/02/24", "周五", "二月", "下午4:05:06", "RM"),
        ] {
            let locale = id.parse().unwrap();
            let mut regional = Regional::from_locale(Some(&locale));
            regional.overrides = None;
            assert_eq!(regional.format_date(date, false).unwrap(), short, "{id}");
            assert_eq!(
                regional.format_date(date, true).unwrap(),
                "2024年2月9日 星期五",
                "{id}"
            );
            let serial =
                crate::date::parse_localized("2024年2月9日 下午4:05:06", &regional).unwrap();
            let short_serial = crate::date::parse_localized(short, &regional).unwrap();
            let year_marked = crate::date::parse_localized("24年2月9日", &regional).unwrap();
            assert_eq!(short_serial, serial.trunc(), "{id}");
            assert_eq!(year_marked, serial.trunc(), "{id}");
            assert_eq!(
                crate::date::format_medium_date(serial, &regional, false),
                Ok("2024年2月9日".into()),
                "{id}"
            );
            assert_eq!(
                crate::date::format_datetime(serial, 3, &regional).unwrap(),
                clock,
                "{id}"
            );
            assert_eq!(
                crate::date::format_medium_time(serial, &regional),
                "下午4:05",
                "{id}"
            );
            assert_eq!(
                crate::date::DatePicture::parse("ddd mmmm h:nn AMPM")
                    .unwrap()
                    .format(serial, &regional, 0, 1)
                    .unwrap(),
                format!("{weekday} {month} 4:05 下午"),
                "{id}",
            );
            let text = regional.format_worksheet_currency("1234.50");
            assert_eq!(text, format!("{currency}1,234.50"), "{id}");
            assert_eq!(
                regional
                    .prepare_conversion(Value::Text(text), &Type::Currency)
                    .unwrap()
                    .convert(&Type::Currency)
                    .unwrap(),
                Value::Currency(12_345_000),
                "{id}"
            );
            assert!(
                crate::date::parse_localized("2024年2月30日", &regional).is_err(),
                "{id}"
            );
        }
    }

    #[test]
    fn turkish_fallback_localizes_dates_numbers_and_currency() {
        let locale = "tr-TR".parse().unwrap();
        let mut regional = Regional::from_locale(Some(&locale));
        regional.overrides = None;
        let day = NaiveDate::from_ymd_opt(2024, 5, 18).unwrap();
        assert_eq!(
            regional.format_date(day, true).unwrap(),
            "18 Mayıs 2024 Cumartesi"
        );
        assert_eq!(regional.format_date(day, false).unwrap(), "18.5.2024");
        assert_eq!(regional.localized_month("MAYIS"), Some(5));
        let serial = crate::date::parse_localized("18 MAYIS 2024", &regional).unwrap();
        assert_eq!(
            crate::date::DatePicture::parse("ddd dd/mmm/yyyy")
                .unwrap()
                .format(serial, &regional, 0, 1)
                .unwrap(),
            "Cmt 18.May.2024",
        );
        assert_eq!(regional.week_defaults(), (1, 1));
        assert_eq!(
            regional.format_number("1234.50", NumberStyle::Currency, true, false, true),
            "₺1.234,50"
        );
        assert_eq!(
            regional.format_number("12.50", NumberStyle::Percent, true, false, true),
            "%12,50"
        );
        let parsed = regional
            .prepare_conversion(Value::Text("₺1.234,50".into()), &Type::Currency)
            .unwrap()
            .convert(&Type::Currency)
            .unwrap();
        assert_eq!(parsed, Value::Currency(12_345_000));
    }

    #[test]
    fn localized_ampm_pictures_round_trip_without_changing_explicit_designators() {
        let picture = crate::date::DatePicture::parse("hh:nn AMPM").unwrap();
        let literal = crate::date::DatePicture::parse("hh:nn am/pm").unwrap();
        for (locale, morning, evening) in [
            ("ja-JP", "午前", "午後"),
            ("nl-NL", "a.m.", "p.m."),
        ] {
            let mut settings = Regional::from_locale(Some(&locale.parse().unwrap()));
            settings.overrides = None;
            for (serial, hour, local, fixed) in [
                (0.0, "12", morning, "am"),
                (0.5, "12", evening, "pm"),
                (0.75, "06", evening, "pm"),
            ] {
                let rendered = picture.format(serial, &settings, 0, 1).unwrap();
                assert_eq!(rendered, format!("{hour}:00 {local}"));
                assert_eq!(crate::date::parse_localized(&rendered, &settings), Ok(serial));
                assert_eq!(literal.format(serial, &settings, 0, 1).unwrap(), format!("{hour}:00 {fixed}"));
            }
        }
    }

    #[test]
    fn japanese_long_date_weekday_follows_the_excel_profile() {
        let mut settings = Regional::from_locale(Some(&"ja-JP".parse().unwrap()));
        settings.overrides = None;
        let day = chrono::NaiveDate::from_ymd_opt(2024, 1, 9).unwrap();
        assert_eq!(settings.format_date_for_host(day, true, false).unwrap(), "2024年1月9日 火曜日");
        assert_eq!(settings.format_date_for_host(day, true, true).unwrap(), "2024年1月9日");
        assert_eq!(settings.format_date(day, false).unwrap(), "2024/01/09");
    }

    #[test]
    fn japanese_medium_date_matches_windows_and_mac_excel() {
        let mut settings = Regional::from_locale(Some(&"ja-JP".parse().unwrap()));
        assert_eq!(
            settings.format_medium_date_parts(2024, 1, 19, true),
            "24-01-19"
        );
        assert_eq!(
            settings.format_medium_date_parts(2024, 1, 19, false),
            "19-1月-24"
        );

        settings.hijri = Some(0);
        assert_eq!(
            settings.format_medium_date_parts(1445, 7, 7, true),
            "45-07-07"
        );
        assert_eq!(settings.format_medium_date_parts(1445, 7, 7, false), "07-رجب-45");
    }

    #[test]
    fn localizes_scientific_notation_during_numeric_string_coercion() {
        use crate::{Value, syntax::Type};

        let regional = Regional::from_locale(Some(&"de-DE".parse().unwrap()));
        let stringify = |number| regional.prepare_conversion(number, &Type::String);
        assert_eq!(
            stringify(Value::Double(-1.234_567_890_123_4e123)),
            Ok(Value::Text("-1,2345678901234E+123".into()))
        );
        assert_eq!(
            stringify(Value::Single(1.234_568e12)),
            Ok(Value::Text("1,234568E+12".into()))
        );
        assert_eq!(stringify(Value::Double(-0.)), Ok(Value::Text("0".into())));
        assert_eq!(
            stringify(Value::LongLong(9_007_199_254_740_993)),
            Ok(Value::Text("9007199254740993".into()))
        );
    }

    #[test]
    fn applies_boolean_markers_and_date_string_coercion_errors() {
        use crate::{
            Value,
            syntax::Type,
            value::{MISMATCH, OVERFLOW},
        };

        let regional = Regional::from_locale(Some(&"en-US".parse().unwrap()));
        let convert = |text: &str, kind: &Type| {
            regional
                .prepare_conversion(Value::Text(text.into()), kind)?
                .convert(kind)
        };
        assert_eq!(convert("#TRUE#", &Type::Boolean), Ok(Value::Boolean(true)));
        assert_eq!(
            convert("#FALSE#", &Type::Boolean),
            Ok(Value::Boolean(false))
        );
        assert_eq!(convert("#true#", &Type::Boolean), Err(MISMATCH));
        assert_eq!(convert("TrUe", &Type::Boolean), Ok(Value::Boolean(true)));
        assert_eq!(convert("1e999", &Type::Date), Err(MISMATCH));
        assert_eq!(convert("1e999", &Type::Double), Err(OVERFLOW));
        assert_eq!(convert("3000000", &Type::Date), Err(OVERFLOW));
    }

    #[test]
    fn normalizes_regional_scientific_notation_with_space_around_markers() {
        use crate::value::Value;

        let locale = "fr-FR".parse().unwrap();
        let regional = Regional::from_locale(Some(&locale));
        for (input, normalized, value) in [
            ("- 1,25 D + 2", "-1.25E+2", -125.),
            ("1\u{202f}234,5 E - 2", "1234.5E-2", 12.345),
            ("2e 3", "2E3", 2000.),
        ] {
            let canonical = regional.normalize_number(input, false).unwrap();
            assert_eq!(canonical, normalized);
            assert_eq!(Value::Text(canonical.into_owned()).number(), Ok(value));
        }
        for invalid in ["1 E -", "1 E 1 2", "1 E - 1,2", "1 D 2 E 3"] {
            assert!(
                regional.normalize_number(invalid, false).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn hijri_adjustment_keeps_parsing_arithmetic_and_formatting_in_sync() {
        use crate::date;
        let locale = "en-US".parse().unwrap();
        let base = date::from_parts(1445, 9, 1, Some(0), 1499).unwrap();
        let next = date::from_parts(1445, 10, 1, Some(0), 1499).unwrap();
        let picture = date::DatePicture::parse("yyyy-mm-dd").unwrap();
        for adjustment in -2_i8..=2 {
            let mut settings = Regional::from_locale(Some(&locale));
            settings.hijri = Some(adjustment);
            let serial =
                date::from_parts(1445, 9, 1, settings.hijri, settings.two_digit_year_max())
                    .unwrap();
            assert_eq!(serial, base - f64::from(adjustment));
            assert_eq!(
                date::parse_localized("1 Ramadan 1445", &settings).unwrap(),
                serial
            );
            assert_eq!(
                picture.format(serial, &settings, 0, 1).unwrap(),
                "1445-09-01"
            );
            assert_eq!(
                date::calendar_component(serial, date::Component::Day, settings.hijri),
                Ok(1)
            );
            assert_eq!(
                date::calendar_part("m", serial, 0, 1, settings.hijri),
                Ok(9)
            );
            assert_eq!(
                date::add("m", 1, serial, settings.hijri),
                Ok(next - f64::from(adjustment))
            );
            assert_eq!(
                date::difference("m", serial - 1., serial, 0, settings.hijri),
                Ok(1)
            );
        }
    }

    #[test]
    fn preserves_finite_and_repeating_windows_digit_grouping_patterns() {
        for (profile, expected) in [
            ("0", "3000000000000"),
            ("3", "3000000000,000"),
            ("3;0", "3,000,000,000,000"),
            ("3;2", "30000000,00,000"),
            ("3;2;0", "30,00,00,00,00,000"),
            ("3;2;1", "3000000,0,00,000"),
            ("3;2;1;0", "3,0,0,0,0,0,0,0,00,000"),
        ] {
            let grouping = DigitGrouping::parse(profile).unwrap();
            let separators = Separators {
                decimal: ".".into(),
                group: Some(",".into()),
                grouping,
            };
            let mut output = String::new();
            write_number_magnitude(&mut output, "3000000000000", "50", &separators, true, true);
            assert_eq!(output, format!("{expected}.50"), "{profile}");
            if profile != "0" {
                assert!(separators.valid_groups(expected, ","), "{profile}");
            }
            assert!(!separators.valid_groups("12,34,56", ","), "{profile}");
        }
        assert!(DigitGrouping::parse("3;0;2").is_none());
        assert!(DigitGrouping::parse("3;;2").is_none());
        assert!(DigitGrouping::parse("3;2;2;2;2;2").is_none());
    }

    #[test]
    fn honors_separate_number_and_currency_groups() {
        use crate::{
            Value,
            syntax::{Binary, Type},
        };

        let mut settings = Regional::from_locale(None);
        settings.date_order = DateOrder::DayMonthYear;
        settings.overrides = Some(LocaleConventions {
            number: Separators {
                decimal: ".".into(),
                group: Some(",".into()),
                grouping: DigitGrouping::repeat_after_first(3, 2),
            },
            money: Separators {
                decimal: ",".into(),
                group: Some(" ".into()),
                grouping: DigitGrouping::repeat_after_first(3, 3),
            },
            currency_symbol: "¤".into(),
            currency_digits: 2,
            number_digits: 3,
            number_leading_zero: false,
            number_negative: Some(4),
            currency_negative: Some(12),
            percent_affixes: None,
            percent_positive: None,
            percent_negative: None,
            percent_symbol: "%".into(),
            negative_sign: "−".into(),
            currency_suffix: true,
            currency_space: Some(' '),
            #[cfg(target_os = "macos")]
            medium_date_pattern: None,
            date_order: DateOrder::DayMonthYear,
            date_patterns: Default::default(),
            #[cfg(windows)]
            era_calendar: None,
            #[cfg(windows)]
            system_profile: false,
            two_digit_year_max: Some(2049),
            date_separator: "-".into(),
            time_separator: ".".into(),
            clock: Some(ClockConventions {
                picture: String::new(),
                twenty_four_hour: false,
                leading_zero: true,
                marker_first: true,
                designators: ["a.m.".into(), "p.m.".into()],
            }),
            months: [const { [const { String::new() }; 12] }; 2],
            alternative_months: Default::default(),
            alternative_months_are_genitive: true,
            weekdays: [const { [const { String::new() }; 7] }; 2],
            #[cfg(target_os = "macos")]
            standalone_weekdays: Default::default(),
            #[cfg(target_os = "macos")]
            narrow_months: Default::default(),
            #[cfg(target_os = "macos")]
            narrow_weekdays: Default::default(),
            week_rules: Some((6, 4)),
        });
        let conventions = settings.overrides.as_mut().unwrap();
        conventions.months[0][0] = "enero".into();
        conventions.months[1][0] = "ene.".into();
        conventions.weekdays[0][0] = "domingo".into();
        #[cfg(target_os = "macos")]
        {
            conventions.medium_date_pattern = Some(String::from("yyyy MMM dd").into());
            assert_eq!(settings.format_medium_date_parts(2024, 1, 19, false), "2024 ene. 19");
            assert_eq!(settings.format_medium_date_parts(2024, 1, 19, true), "19-ene.-24");
            for adjustment in [-2, 0, 2] {
                settings.hijri = Some(adjustment);
                let medium = settings.format_medium_date_parts(1445, 12, 9, false);
                assert_eq!(medium, "1445 Dhu al-Hijjah 09");
                assert_eq!(settings.parse_profile_date(&medium), Some((1445, 12, 9)));
            }
            settings.overrides.as_mut().unwrap().medium_date_pattern.as_mut().unwrap().gregorian_only = true;
            assert_eq!(settings.format_medium_date_parts(1445, 12, 9, false), "09-Dhu al-Hijjah-45");
            settings.hijri = None;
            settings.overrides.as_mut().unwrap().medium_date_pattern = None;
        }
        for (picture, expected) in [("#,##0", "−12,34,567"), ("0;-0", "-1234567")] {
            assert_eq!(
                crate::format_picture::NumericPicture::parse(picture)
                    .unwrap()
                    .format(&Value::Long(-1_234_567), &settings)
                    .unwrap()
                    .as_deref(),
                Some(expected),
            );
        }
        assert_eq!(settings.month_name(1, false), "enero");
        assert_eq!(settings.localized_month("ENE."), Some(1));
        assert_eq!(
            crate::date::parse_localized("19 ene. 2024", &settings).unwrap(),
            crate::date::parse("2024-01-19").unwrap()
        );
        assert_eq!(settings.weekday_name(0, false), "domingo");
        for (year, expected) in [(0, "2000-01-19"), (49, "2049-01-19"), (50, "1950-01-19")] {
            let expected = crate::date::parse(expected).unwrap();
            assert_eq!(
                crate::date::parse_localized(&format!("19-01-{year:02}"), &settings).unwrap(),
                expected,
            );
            assert_eq!(
                crate::date::from_parts(year, 1, 19, settings.hijri, settings.two_digit_year_max())
                    .unwrap(),
                expected,
            );
        }
        assert_eq!(settings.week_defaults(), (6, 4));
        let signed = settings.format_number("-12.50", NumberStyle::Number, true, false, false);
        assert_eq!(signed, "−12.50");
        assert_eq!(settings.normalize_number(&signed, false).unwrap(), "-12.50");
        assert_eq!(settings.negative_currency_style(), 2);
        for layout in 0..=16 {
            settings.overrides.as_mut().unwrap().currency_negative = Some(layout);
            let amount = settings.format_worksheet_currency("-1234.50");
            assert_eq!(settings.normalize_number(&amount, true).unwrap(), "-1234.50", "{layout}: {amount}");
            assert!(settings.normalize_number(&format!("-{amount}"), true).is_err());
        }
        settings.overrides.as_mut().unwrap().currency_negative = Some(12);
        for layout in 0..=4 {
            settings.overrides.as_mut().unwrap().number_negative = Some(layout);
            let amount = settings.format_number_with_sign("-12.50", NumberStyle::Number, true, None, true);
            assert_eq!(settings.normalize_number(&amount, false).unwrap(), "-12.50", "{layout}: {amount}");
            assert!(settings.normalize_number(&format!("+{amount}"), false).is_err());
        }
        settings.overrides.as_mut().unwrap().percent_affixes = Some([
            ("".into(), "\u{a0}٪".into()),
            ("−".into(), "\u{a0}٪".into()),
        ]);
        for (value, parentheses, expected) in [
            ("12", None, "12\u{a0}٪"),
            ("-12", None, "−12\u{a0}٪"),
            ("-12", Some(true), "(12\u{a0}٪)"),
        ] {
            assert_eq!(
                settings.format_number_with_sign(value, NumberStyle::Percent, true, parentheses, false),
                expected
            );
        }
        settings.overrides.as_mut().unwrap().percent_affixes = None;
        settings.overrides.as_mut().unwrap().percent_symbol = "％".into();
        for (index, expected) in ["12 ％", "12％", "％12", "％ 12"].iter().enumerate() {
            settings.overrides.as_mut().unwrap().percent_positive = Some(index);
            assert_eq!(settings.format_number_with_sign("12", NumberStyle::Percent, true, None, false), *expected);
            assert_eq!(
                settings.format_number_with_sign("-12", NumberStyle::Percent, true, Some(true), false),
                format!("({expected})")
            );
        }
        for (index, expected) in [
            "−12 ％", "−12％", "−％12", "％−12", "％12−", "12−％",
            "12％−", "−％ 12", "12 ％−", "％ 12−", "％ −12", "12− ％",
        ].iter().enumerate() {
            settings.overrides.as_mut().unwrap().percent_negative = Some(index);
            assert_eq!(settings.format_number_with_sign("-12", NumberStyle::Percent, true, None, false), *expected);
        }
        settings.overrides.as_mut().unwrap().percent_negative = None;
        settings.overrides.as_mut().unwrap().percent_positive = None;
        settings.overrides.as_mut().unwrap().percent_symbol = "%".into();
        let alternate = &mut settings;
        alternate.overrides.as_mut().unwrap().negative_sign = "minus".into();
        assert_eq!(
            alternate.format_number("-12.50", NumberStyle::Percent, true, false, false),
            "minus12.50%"
        );
        assert_eq!(alternate.normalize_number("minus12.50", false).unwrap(), "-12.50");
        alternate.overrides.as_mut().unwrap().negative_sign.clear();
        assert_eq!(
            alternate.format_number_with_sign("-12.50", NumberStyle::Number, true, None, false),
            "12.50 -"
        );
        alternate.overrides.as_mut().unwrap().negative_sign = "−".into();
        assert_eq!(settings.number_digits(), 3);
        assert!(!settings.number_leading_zero());
        assert_eq!(
            settings.format_number_with_sign("-0.125", NumberStyle::Number, false, None, true),
            ".125 −"
        );
        assert_eq!(
            settings.format_number_with_sign("-1234.50", NumberStyle::Currency, true, None, true),
            "¤ −1 234,50"
        );
        assert_eq!(
            settings.format_number_with_sign("-1234.50", NumberStyle::Currency, true, Some(true), true),
            "(1 234,50 ¤)"
        );
        assert_eq!(
            settings.normalize_number("12,34,567.50", false).unwrap(),
            "1234567.50"
        );
        assert_eq!(
            settings.format_number("1234567.50", NumberStyle::Number, true, false, true),
            "12,34,567.50"
        );
        assert_eq!(
            settings.normalize_number("(1 234,50 ¤)", true).unwrap(),
            "-1234.50"
        );
        assert_eq!(
            settings.format_number("1234.50", NumberStyle::Currency, true, false, true),
            "1 234,50 ¤"
        );
        assert!(settings.normalize_number("1,234,567.50", false).is_err());
        assert!(settings.normalize_number("1234.50 ¤", true).is_err());
        assert_eq!(
            settings.normalize_number("1.25D+2", false).unwrap(),
            "1.25E+2"
        );
        for (input, expected) in [("1,234", "1234"), ("1,234 ¤", "1.234"), ("1,25 ¤", "1.25")] {
            assert_eq!(
                settings.prepare_binary(
                    Binary::Multiply,
                    Value::Currency(10_000),
                    Value::Text(input.into()),
                    [false; 2],
                ),
                Ok((Value::Currency(10_000), Value::Text(expected.into())))
            );
        }
        for (input, kind, expected) in [
            ("1,234", Type::Double, Value::Double(1234.)),
            ("1,234 ¤", Type::Double, Value::Double(1.234)),
            ("1,234", Type::Currency, Value::Currency(12_340)),
            ("1.234", Type::Currency, Value::Currency(12_340)),
        ] {
            assert_eq!(
                settings
                    .prepare_conversion(Value::Text(input.into()), &kind)
                    .and_then(|value| value.convert(&kind)),
                Ok(expected)
            );
        }
        let date = chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        assert_eq!(settings.format_date(date, false).unwrap(), "29-02-2024");

        let serial = crate::date::parse("2024-02-29 16:05:06").unwrap();
        let picture = crate::date::DatePicture::parse(r"dd/mm/yyyy hh:mm:ss AMPM \:\/").unwrap();
        assert_eq!(
            picture.format(serial, &settings, 0, 1).unwrap(),
            "29-02-2024 04.05.06 p.m. :/"
        );
        let picture = crate::date::DatePicture::parse("hh:mm AM/PM").unwrap();
        assert_eq!(picture.format(serial, &settings, 0, 1).unwrap(), "04.05 PM");
        let picture = crate::format_picture::NumericPicture::parse(r":0.00/\:\/").unwrap();
        assert_eq!(
            picture
                .format(&crate::Value::Double(1.5), &settings)
                .unwrap(),
            Some(".1.50-:/".into())
        );
        let overrides = settings.overrides.as_mut().unwrap();
        overrides.date_separator = "·".into();
        overrides.time_separator = "∶".into();
        assert_eq!(settings.format_date(date, false).unwrap(), "29·02·2024");
        let time = chrono::NaiveTime::from_hms_opt(16, 5, 6).unwrap();
        assert_eq!(settings.format_time(time, true), "p.m. 04∶05∶06");
        assert_eq!(settings.format_time(time, false), "16∶05");
        for time in ["4∶05∶06 p.m.", "P.M. 4∶05∶06"] {
            assert_eq!(
                crate::date::parse_localized(&format!("29·02·2024 {time}"), &settings).unwrap(),
                serial
            );
        }
        assert!(crate::date::parse_localized("29··02·2024", &settings).is_err());
        let overrides = settings.overrides.as_mut().unwrap();
        overrides.date_separator = "·/·".into();
        overrides.time_separator = "∶.".into();
        let date_picture = crate::date::DatePicture::parse(r"dd/mm/yyyy hh:mm:ss AMPM \:\/").unwrap();
        assert_eq!(
            date_picture.format(serial, &settings, 0, 1).unwrap(),
            "29·/·02·/·2024 04∶.05∶.06 p.m. :/"
        );
        let numeric_picture = crate::format_picture::NumericPicture::parse(r":0.00/\:\/").unwrap();
        assert_eq!(
            numeric_picture.format(&Value::Double(1.5), &settings).unwrap(),
            Some("∶.1.50·/·:/".into())
        );
        assert_eq!(settings.worksheet_international(17), Some(Value::Text("·/·".into())));
        assert_eq!(settings.worksheet_international(18), Some(Value::Text("∶.".into())));
        assert_eq!(settings.format_time(time, false), "16∶.05");
        assert_eq!(
            crate::date::parse_localized("29·/·02·/·2024 p.m. 04∶.05∶.06", &settings).unwrap(),
            serial
        );
        assert!(crate::date::parse_localized("29·/·02·/·2024 16∶.∶.05", &settings).is_err());
        let overrides = settings.overrides.as_mut().unwrap();
        overrides.date_separator = "·".into();
        overrides.time_separator = "∶".into();
        settings.hijri = Some(0);
        let hijri = settings.format_date(date, false).unwrap();
        assert!(hijri.contains('·'));
        assert_eq!(
            crate::date::parse_localized(&hijri, &settings).unwrap(),
            serial.trunc()
        );
        settings
            .overrides
            .as_mut()
            .unwrap()
            .clock
            .as_mut()
            .unwrap()
            .twenty_four_hour = true;
        assert_eq!(settings.format_time(time, true), "16∶05∶06");

        let local_period = crate::date::DatePicture::parse("hh:mm:ss ampm").unwrap();
        let explicit_period = crate::date::DatePicture::parse("hh:mm A/P").unwrap();
        let midnight = crate::date::parse("00:00:00").unwrap();
        let noon = crate::date::parse("12:00:00").unwrap();
        for (date_time, expected) in [
            (serial, "04∶05∶06 p.m."),
            (midnight, "12∶00∶00 a.m."),
            (noon, "12∶00∶00 p.m."),
        ] {
            let text = local_period.format(date_time, &settings, 0, 1).unwrap();
            assert_eq!(text, expected);
            let day_fraction = date_time - date_time.trunc();
            let parsed = crate::date::parse_localized(&text, &settings).unwrap();
            assert!((parsed - day_fraction).abs() < 1.0e-11, "{text}");
        }
        let clock = settings.overrides.as_mut().unwrap().clock.as_mut().unwrap();
        let designators = std::mem::take(&mut clock.designators);
        assert_eq!(
            local_period.format(serial, &settings, 0, 1).unwrap(),
            "04∶05∶06 "
        );
        assert_eq!(
            explicit_period.format(serial, &settings, 0, 1).unwrap(),
            "04∶05 P"
        );
        settings
            .overrides
            .as_mut()
            .unwrap()
            .clock
            .as_mut()
            .unwrap()
            .designators = designators;

        let clock = settings.overrides.as_mut().unwrap().clock.as_mut().unwrap();
        clock.picture = "t hh'時' m'分' ss'秒' 'o''clock'".into();
        assert_eq!(settings.format_time(time, true), "p 04時 5分 06秒 o'clock");
        assert_eq!(settings.format_time(time, false), "16∶05");
        settings
            .overrides
            .as_mut()
            .unwrap()
            .clock
            .as_mut()
            .unwrap()
            .picture = "H.mm.ss tt".into();
        assert_eq!(settings.format_time(time, true), "16.05.06 p.m.");
        settings.hijri = None;
        let clock = settings.overrides.as_mut().unwrap().clock.as_mut().unwrap();
        clock.picture = "HH:mm''ss".into();
        let mixed = settings.format_time(time, true);
        assert_eq!(mixed, "16:05'06");
        assert_eq!(
            crate::date::parse_localized(&format!("29·02·2024 {mixed}"), &settings),
            Ok(serial)
        );
        assert!(crate::date::parse_localized("29·02·2024 16:65'06", &settings).is_err());
        let clock = settings.overrides.as_mut().unwrap().clock.as_mut().unwrap();
        clock.picture = "tt h'時' mm'分' ss'秒'".into();
        clock.twenty_four_hour = false;
        let mixed = settings.format_time(time, true);
        assert_eq!(mixed, "p.m. 4時 05分 06秒");
        assert_eq!(
            crate::date::parse_localized(&format!("29·02·2024 {mixed}"), &settings),
            Ok(serial)
        );
        assert_eq!(crate::date::parse_localized("A.M. 12時 00分 00秒", &settings), Ok(0.));
        assert_eq!(crate::date::parse_localized("P.M. 12時 00分 00秒", &settings), Ok(0.5));
        assert!(crate::date::parse_localized("p.m. 14時 05分 06秒", &settings).is_err());
        settings.overrides.as_mut().unwrap().date_patterns =
            ["yyyy-MM-dd", "dddd, d 'de' MMMM 'de' yyyy"].map(|s| s.to_owned().into());
        let date = chrono::NaiveDate::from_ymd_opt(2024, 1, 7).unwrap();
        assert_eq!(settings.format_date(date, false).unwrap(), "2024-01-07");
        assert_eq!(
            settings.format_date(date, true).unwrap(),
            "domingo, 7 de enero de 2024"
        );
        assert_eq!(
            settings
                .format_profile_date(date, "d 'o''clock' MMM yy")
                .unwrap(),
            "7 o'clock ene. 24"
        );
        settings.overrides.as_mut().unwrap().alternative_months[0][0] = "січня".into();
        assert_eq!(
            settings.format_profile_date(date, "d MMMM yyyy").unwrap(),
            "7 січня 2024"
        );
        assert_eq!(
            settings
                .format_profile_date(date, "dddd 'dd' MMMM yyyy")
                .unwrap(),
            "domingo dd enero 2024"
        );
        assert_eq!(
            settings.format_profile_date(date, "d MMM yy").unwrap(),
            "7 ene. 24"
        );
        settings.overrides.as_mut().unwrap().alternative_months[1][0] = "січ.".into();
        assert_eq!(
            settings.format_profile_date(date, "dd MMM yy").unwrap(),
            "07 січ. 24"
        );
        assert_eq!(
            settings.format_profile_date(date, "'dd' MMM yy").unwrap(),
            "dd ene. 24"
        );
        assert_eq!(
            settings.format_profile_date(date, "d LLL yyyy").unwrap(),
            "7 ene. 2024"
        );
        for (picture, expected) in [
            ("d mmmm yyyy", "7 січня 2024"),
            ("mmm dd", "січ. 07"),
            (r#""d" mmmm"#, "d enero"),
            ("mmm yyyy", "ene. 2024"),
        ] {
            let result = crate::date::DatePicture::parse(picture).unwrap()
                .format(crate::date::parse("2024-01-07").unwrap(), &settings, 1, 1).unwrap();
            assert_eq!(result, expected, "{picture}");
        }
        for (windows, expected) in [(true, "07-січ.-24"), (false, "07-січ-24")] {
            let medium = settings.format_medium_date_parts(2024, 1, 7, windows);
            assert_eq!(medium, expected);
            assert_eq!(
                crate::date::parse_localized(&medium, &settings).and_then(crate::date::calendar_day),
                Ok(date),
            );
        }
        settings.overrides.as_mut().unwrap().alternative_months[1][0].clear();
        settings.overrides.as_mut().unwrap().date_patterns =
            ["yy' year 'MMMM''dd", "dddd, d MMMM yyyy"].map(|s| s.to_owned().into());
        let custom = settings.format_date(date, false).unwrap();
        assert_eq!(custom, "24 year січня'07");
        let parsed_date = |input| {
            crate::date::parse_localized(input, &settings).and_then(crate::date::calendar_day)
        };
        assert_eq!(parsed_date(&custom), Ok(date));
        assert_eq!(
            parsed_date("49 year СІЧНЯ'07"),
            Ok(chrono::NaiveDate::from_ymd_opt(2049, 1, 7).unwrap())
        );
        assert_eq!(
            parsed_date("50 year січня'07"),
            Ok(chrono::NaiveDate::from_ymd_opt(1950, 1, 7).unwrap())
        );
        assert!(parsed_date("domingo, 7 enero 2024").is_err());

        settings.date_order = DateOrder::YearMonthDay;
        settings.overrides.as_mut().unwrap().date_patterns =
            ["yyyy-dd-MM", "dddd, d MMMM yyyy"].map(|s| s.to_owned().into());
        let parsed_date = |input| {
            crate::date::parse_localized(input, &settings).and_then(crate::date::calendar_day)
        };
        assert_eq!(
            parsed_date("2024-29-02"),
            Ok(chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap())
        );
        assert_eq!(
            parsed_date("2024-03-02"),
            Ok(chrono::NaiveDate::from_ymd_opt(2024, 2, 3).unwrap())
        );
        assert!(parsed_date("2023-29-02").is_err());
        assert!(parsed_date("2024-01-13").is_err());

        settings.overrides.as_mut().unwrap().date_patterns =
            ["yyyy'年 'dd'日 'MM'月'", "dddd, d MMMM yyyy"].map(|s| s.to_owned().into());
        let leap_day = chrono::NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
        let custom = settings.format_date(leap_day, false).unwrap();
        assert_eq!(custom, "2024年 29日 02月");
        assert_eq!(
            crate::date::parse_localized(&custom, &settings),
            Ok(serial.floor())
        );
        let clock = settings.format_time(time, true);
        assert_eq!(
            crate::date::parse_localized(&format!("{custom} {clock}"), &settings),
            Ok(serial)
        );
        assert!(crate::date::parse_localized("2023年 29日 02月", &settings).is_err());

        settings.overrides.as_mut().unwrap().date_patterns =
            ["y.MM.dd", "dddd, d MMMM yyyy"].map(|s| s.to_owned().into());
        assert!(crate::date::parse_localized("4.13.02", &settings).is_err());
        assert!(crate::date::parse_localized("4.13.02 16:05", &settings).is_err());

        settings.overrides.as_mut().unwrap().number.grouping = DigitGrouping::parse("3;2").unwrap();
        let picture = crate::format_picture::NumericPicture::parse("#,##0.00").unwrap();
        assert_eq!(
            picture.format(&Value::Double(12_345_678.5), &settings).unwrap(),
            Some("123,45,678.50".into())
        );
        assert_eq!(
            settings.normalize_number("123,45,678.50", false).unwrap(),
            "12345678.50"
        );
        assert!(settings.normalize_number("1,23,45,678.50", false).is_err());

        let profile = settings.overrides.as_mut().unwrap();
        profile.number.decimal = "d·".into();
        profile.number.group = Some("e|".into());
        profile.money.decimal = "::".into();
        profile.money.group = Some("·>".into());
        let value = Value::Double(12_345.625);
        assert_eq!(
            picture.format(&value, &settings).unwrap().as_deref(),
            Some("12e|345d·63")
        );
        assert_eq!(
            settings.prepare_conversion(value, &Type::String).unwrap(),
            Value::Text("12345d·625".into())
        );
        let currency = settings.format_number("12345.62", NumberStyle::Currency, true, false, true);
        assert_eq!(currency, "12·>345::62 ¤");
        assert_eq!(
            settings.normalize_number(&currency, true).unwrap(),
            "12345.62"
        );
        assert_eq!(
            settings.normalize_number("12e|345d·625E+2", false).unwrap(),
            "12345.625E+2"
        );
        assert!(settings.normalize_number("12e|34d·625", false).is_err());
        assert!(settings.normalize_number("12|345d·625", false).is_err());
        assert!(settings.normalize_number("12e|345d·6e|25", false).is_err());
        assert_eq!(
            settings.worksheet_international(3),
            Some(Value::Text("d·".into()))
        );
        assert_eq!(
            settings.worksheet_international(4),
            Some(Value::Text("e|".into()))
        );
    }
}
