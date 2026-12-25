// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use core_foundation::{
    array::CFArray,
    base::{CFType, TCFType},
    number::CFNumber,
    string::CFString,
};
use core_foundation_sys::{
    base::CFTypeRef,
    calendar::{CFCalendarGetFirstWeekday, CFCalendarGetMinimumDaysInFirstWeek},
    date_formatter::*,
    locale::{CFLocaleCreate, CFLocaleRef},
    number_formatter::*,
    string::CFStringRef,
};
use icu_locale_core::Locale;
use std::ptr;

use super::{ClockConventions, DateOrder, DigitGrouping, LocaleConventions, Separators};

fn owned(value: CFTypeRef) -> Option<CFType> {
    // CF Create and Copy return an owned reference, or null on failure.
    (!value.is_null()).then(|| unsafe { CFType::wrap_under_create_rule(value) })
}

fn string(value: CFType) -> Option<String> {
    Some(value.downcast_into::<CFString>()?.to_string())
}

fn symbols<const N: usize>(value: CFType) -> Option<[String; N]> {
    let array = value.downcast_into::<CFArray>()?;
    if array.len() != N as isize {
        return None;
    }
    array
        .iter()
        .map(|value| {
            // CFDateFormatter symbol arrays retain their elements for the array's lifetime.
            if value.is_null() {
                return None;
            }
            string(unsafe { CFType::wrap_under_get_rule(*value) })
        })
        .collect::<Option<Vec<_>>>()?
        .try_into()
        .ok()
}

fn date_formatter(
    locale: CFLocaleRef,
    date: CFDateFormatterStyle,
    time: CFDateFormatterStyle,
) -> Option<CFType> {
    // The caller retains the locale for the duration of formatter creation.
    owned(unsafe { CFDateFormatterCreate(ptr::null(), locale, date, time) }.cast())
}

fn picture(formatter: &CFType) -> Option<String> {
    // The formatter owns the borrowed picture.
    let value = unsafe { CFDateFormatterGetFormat(formatter.as_CFTypeRef().cast_mut().cast()) };
    (!value.is_null()).then(|| unsafe { CFString::wrap_under_get_rule(value) }.to_string())
}

fn date_property(formatter: &CFType, key: CFStringRef) -> Option<CFType> {
    owned(unsafe { CFDateFormatterCopyProperty(formatter.as_CFTypeRef().cast_mut().cast(), key) })
}

// Translate Foundation's Unicode date fields into the profile fields used by the runtime.
fn profile_picture(picture: &str, clock: bool) -> Option<String> {
    translate_picture(picture, clock, |_| None)
}

fn translate_picture(
    picture: &str,
    clock: bool,
    mut era_symbol: impl FnMut(usize) -> Option<String>,
) -> Option<String> {
    let mut result = String::new();
    let mut quoted = false;
    let mut chars = picture.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            result.push(ch);
            if chars.next_if_eq(&ch).is_some() {
                result.push(ch);
            } else {
                quoted = !quoted;
            }
        } else if quoted || !ch.is_ascii_alphabetic() {
            result.push(ch);
        } else {
            let width = 1 + std::iter::from_fn(|| chars.next_if_eq(&ch)).count();
            let (field, width) = match (clock, ch) {
                (false, 'G') if width <= 4 => {
                    let era = era_symbol(width).filter(|name| !name.is_empty())?;
                    result.push('\'');
                    result.push_str(&era.replace('\'', "''"));
                    result.push('\'');
                    continue;
                }
                (false, 'y') => ('y', if width == 2 { 2 } else { 4 }),
                (false, 'M' | 'L') if width <= 5 => (ch, width),
                (false, 'd') => ('d', width.min(2)),
                (false, 'c') if (3..=5).contains(&width) => ('c', width),
                (false, 'e') if (3..=5).contains(&width) => ('d', width),
                (false, 'E') if width <= 5 => ('d', width.max(3)),
                (true, 'h' | 'K' | 'H' | 'k') => (ch, width.min(2)),
                (true, 'm' | 's') => (ch, width.min(2)),
                (true, 'a' | 'b' | 'B') => ('t', 2),
                _ => return None,
            };
            result.extend(std::iter::repeat_n(field, width));
        }
    }
    (!quoted).then_some(result)
}

// The entire VBA Date domain is in the second Gregorian era. Resolve
// the localized label once and quote it for both parsing and rendering.
fn native_date_picture(formatter: &CFType) -> Option<super::RegionalDatePicture> {
    let mut gregorian_only = false;
    let source = translate_picture(&picture(formatter)?, false, |width| {
        let property = unsafe {
            if width == 4 {
                kCFDateFormatterLongEraSymbols
            } else {
                kCFDateFormatterEraSymbols
            }
        };
        let [_, current] = symbols(date_property(formatter, property)?)?;
        gregorian_only = true;
        Some(current)
    })?;
    Some(super::RegionalDatePicture {
        source,
        gregorian_only,
        ..Default::default()
    })
}

fn date_order(picture: &str) -> DateOrder {
    let mut order = DateOrder::MonthDayYear;
    let _ = super::format_profile_picture(picture, "dMLy", |_, field, _| {
        order = match field {
            'd' => DateOrder::DayMonthYear,
            'y' => DateOrder::YearMonthDay,
            _ => DateOrder::MonthDayYear,
        };
        None
    });
    order
}

fn separator(picture: &str, characters: &[char], fallback: char) -> char {
    picture
        .chars()
        .find(|ch| characters.contains(ch))
        .unwrap_or(fallback)
}

struct NumberFormatter(CFType);

impl NumberFormatter {
    fn new(locale: CFLocaleRef, style: CFNumberFormatterStyle) -> Option<Self> {
        owned(unsafe { CFNumberFormatterCreate(ptr::null(), locale, style) }.cast()).map(Self)
    }

    fn property(&self, key: CFStringRef) -> Option<CFType> {
        owned(unsafe {
            CFNumberFormatterCopyProperty(self.0.as_CFTypeRef().cast_mut().cast(), key)
        })
    }

    fn text(&self, key: CFStringRef) -> Option<String> {
        string(self.property(key)?)
    }

    fn number(&self, key: CFStringRef) -> Option<usize> {
        self.property(key)?
            .downcast_into::<CFNumber>()?
            .to_i64()?
            .try_into()
            .ok()
    }

    fn separators(&self, currency: bool) -> Option<Separators> {
        // The process-global keys are immutable Core Foundation string constants.
        let (decimal_key, group_key, first_key, secondary_key) = unsafe {
            let (decimal, group) = if currency {
                (
                    kCFNumberFormatterCurrencyDecimalSeparator,
                    kCFNumberFormatterCurrencyGroupingSeparator,
                )
            } else {
                (
                    kCFNumberFormatterDecimalSeparator,
                    kCFNumberFormatterGroupingSeparator,
                )
            };
            (
                decimal,
                group,
                kCFNumberFormatterGroupingSize,
                kCFNumberFormatterSecondaryGroupingSize,
            )
        };
        let decimal = self.text(decimal_key).filter(|text| !text.is_empty())?;
        let group = self.text(group_key).filter(|text| !text.is_empty());
        let first_group = self.number(first_key).filter(|&size| size > 0).unwrap_or(3);
        let repeated_group = self
            .number(secondary_key)
            .filter(|&size| size > 0)
            .unwrap_or(first_group);
        Some(Separators {
            decimal: decimal.into(),
            group: group.map(Into::into),
            grouping: DigitGrouping::repeat_after_first(first_group, repeated_group),
        })
    }
}

pub(super) fn conventions(locale: &Locale) -> Option<LocaleConventions> {
    // VBA starts in Gregorian mode, even in regions with another default calendar.
    let name = CFString::new(&format!("{}@calendar=gregorian", locale.id));
    let locale = owned(unsafe { CFLocaleCreate(ptr::null(), name.as_concrete_TypeRef()) }.cast())?;
    let handle = locale.as_CFTypeRef().cast();
    let short = date_formatter(handle, kCFDateFormatterShortStyle, kCFDateFormatterNoStyle)?;
    let medium = date_formatter(handle, kCFDateFormatterMediumStyle, kCFDateFormatterNoStyle)?;
    let full = date_formatter(handle, kCFDateFormatterFullStyle, kCFDateFormatterNoStyle)?;
    let time = date_formatter(handle, kCFDateFormatterNoStyle, kCFDateFormatterMediumStyle)?;
    let short_picture = native_date_picture(&short)?;
    let medium_date_pattern = native_date_picture(&medium);
    let long_picture = native_date_picture(&full)?;
    let time_picture = profile_picture(&picture(&time)?, true)?;
    let date_order = date_order(&short_picture.source);
    let date_separator = separator(&short_picture.source, &['/', '.', '-'], '/');
    let time_separator = separator(&time_picture, &[':', '.'], ':');

    let decimal = NumberFormatter::new(handle, kCFNumberFormatterDecimalStyle)?;
    let currency = NumberFormatter::new(handle, kCFNumberFormatterCurrencyStyle)?;
    // Preserve non-breaking spaces and directional marks in native percent patterns.
    let percent_affixes = NumberFormatter::new(handle, kCFNumberFormatterPercentStyle)
        .and_then(|percent| unsafe {
            let symbol = percent.text(kCFNumberFormatterPercentSymbol)?;
            let pair = |prefix, suffix| {
                let prefix = percent.text(prefix)?;
                let suffix = percent.text(suffix)?;
                (!symbol.is_empty() && (prefix.contains(&symbol) || suffix.contains(&symbol)))
                    .then_some((prefix, suffix))
            };
            Some([
                pair(kCFNumberFormatterPositivePrefix, kCFNumberFormatterPositiveSuffix)?,
                pair(kCFNumberFormatterNegativePrefix, kCFNumberFormatterNegativeSuffix)?,
            ])
        });
    let number = decimal.separators(false)?;
    let money = currency.separators(true).unwrap_or_else(|| number.clone());
    // The global keys below are immutable CFString constants with process lifetime.
    let (
        months,
        weekdays,
        designators,
        currency_symbol,
        currency_digits,
        suffix,
        prefix,
        negative_sign,
    ) = unsafe {
        (
            [
                kCFDateFormatterMonthSymbols,
                kCFDateFormatterShortMonthSymbols,
            ],
            [
                kCFDateFormatterWeekdaySymbols,
                kCFDateFormatterShortWeekdaySymbols,
            ],
            [kCFDateFormatterAMSymbol, kCFDateFormatterPMSymbol],
            currency.text(kCFNumberFormatterCurrencySymbol)?,
            currency
                .number(kCFNumberFormatterMinFractionDigits)
                .unwrap_or(2)
                .min(28) as u32,
            currency
                .text(kCFNumberFormatterPositiveSuffix)
                .unwrap_or_default(),
            currency
                .text(kCFNumberFormatterPositivePrefix)
                .unwrap_or_default(),
            decimal
                .text(kCFNumberFormatterMinusSign)
                .unwrap_or_else(|| "-".into()),
        )
    };
    let currency_suffix = suffix.contains(&currency_symbol);
    let currency_space = if currency_suffix {
        suffix.chars().next().filter(|ch| ch.is_whitespace())
    } else {
        prefix.chars().next_back().filter(|ch| ch.is_whitespace())
    };
    let month_symbols = |key| symbols(date_property(&short, key)?);
    let weekday_symbols = |key| symbols(date_property(&short, key)?);
    let [full_months, short_months] = months;
    // Stand-alone month names can have a different grammatical case.
    let alternative_months = unsafe {
        [
            kCFDateFormatterStandaloneMonthSymbols,
            kCFDateFormatterShortStandaloneMonthSymbols,
        ]
    }
    .map(|key| month_symbols(key).unwrap_or_default());
    let [full_weekdays, short_weekdays] = weekdays;
    let week_rules =
        date_property(&short, unsafe { kCFDateFormatterCalendar }).and_then(|calendar| {
            // These Core Foundation functions take a CFCalendarRef. The sys crate
            // declares CFCalendarIdentifier for both opaque pointer parameters.
            let reference = calendar.as_CFTypeRef().cast();
            let (weekday, days) = unsafe {
                (
                    CFCalendarGetFirstWeekday(reference),
                    CFCalendarGetMinimumDaysInFirstWeek(reference),
                )
            };
            (1..=7)
                .contains(&weekday)
                .then_some((weekday as u32 - 1, days as u32))
        });
    let clock = ClockConventions {
        twenty_four_hour: time_picture.contains(['H', 'k']),
        leading_zero: ["HH", "hh", "KK", "kk"].iter().any(|pattern| time_picture.contains(pattern)),
        marker_first: time_picture.starts_with("tt"),
        picture: time_picture,
        designators: designators.map(|key| {
            date_property(&time, key)
                .and_then(string)
                .unwrap_or_default()
        }),
    };
    Some(LocaleConventions {
        number,
        number_digits: 2,
        number_leading_zero: true,
        number_negative: None,
        currency_negative: None,
        percent_affixes,
        percent_positive: None,
        percent_negative: None,
        percent_symbol: "%".into(),
        negative_sign,
        money,
        currency_symbol,
        currency_digits,
        currency_suffix,
        currency_space,
        date_order,
        date_patterns: [short_picture, long_picture],
        medium_date_pattern,
        two_digit_year_max: None,
        date_separator: date_separator.to_string(),
        time_separator: time_separator.to_string(),
        clock: Some(clock),
        months: [month_symbols(full_months)?, month_symbols(short_months)?],
        alternative_months,
        alternative_months_are_genitive: false,
        // Foundation distinguishes free-standing names (cccc) from
        // inflected weekday names in a date expression (EEEE).
        narrow_months: unsafe {
            [kCFDateFormatterVeryShortMonthSymbols, kCFDateFormatterVeryShortStandaloneMonthSymbols]
        }
        .map(|key| month_symbols(key).unwrap_or_default()),
        narrow_weekdays: unsafe {
            [kCFDateFormatterVeryShortWeekdaySymbols, kCFDateFormatterVeryShortStandaloneWeekdaySymbols]
        }
        .map(|key| weekday_symbols(key).unwrap_or_default()),
        standalone_weekdays: unsafe {
            [kCFDateFormatterStandaloneWeekdaySymbols, kCFDateFormatterShortStandaloneWeekdaySymbols]
        }.map(|key| weekday_symbols(key).unwrap_or_default()),
        weekdays: [
            weekday_symbols(full_weekdays)?,
            weekday_symbols(short_weekdays)?,
        ],
        week_rules,
    })
}

#[cfg(test)]
mod tests {
    use crate::{Host, Value, parse_module};

    struct LocaleHost(&'static str);
    impl Host for LocaleHost {
        fn comparison_locale(&self) -> Option<&str> {
            Some(self.0)
        }
    }

    #[test]
    fn finnish_standalone_weekday_keeps_the_native_profile_and_clock() {
        assert_eq!(super::profile_picture("cccc d. MMMM y", false).unwrap(), "cccc d. MMMM yyyy");
        assert_eq!(super::profile_picture("eee 'c' d", false).unwrap(), "ddd 'c' d");
        assert!(super::profile_picture("cc", false).is_none());
        let profile = super::conventions(&"fi-FI".parse().unwrap()).unwrap();
        assert_eq!(profile.standalone_weekdays[0][5].to_lowercase(), "perjantai");
        let result = parse_module(r#"
Sub Main()
    Dim dt As Date
    dt = #2/9/2024#
    Debug.Print Format$(dt, "Long Date")
    Debug.Print Format$(dt, "Medium Date")
    Debug.Print CDate(Format$(dt, "Medium Date")) = dt
    Debug.Print Format$(#4:05:06 PM#, "hh:nn:ss")
End Sub
"#).unwrap().load().unwrap().invoke_with_host("Main", &[], &mut LocaleHost("fi-FI")).unwrap();
        assert_eq!(result.immediate_output[0].to_lowercase(), "perjantai 9. helmikuuta 2024");
        assert_eq!(&result.immediate_output[1..], ["9.2.2024", "True", "16.05.06"]);
    }

    #[test]
    fn native_hour_cycles_round_trip_midnight_and_noon() {
        for (pattern, midnight, noon, invalid) in [
            ("KK:mm a", "00:15 AM", "00:15 PM", "12:15 PM"),
            ("kk:mm", "24:15", "12:15", "00:15"),
            ("hh:mm a", "12:15 AM", "12:15 PM", "00:15 AM"),
            ("HH:mm", "00:15", "12:15", "24:15"),
        ] {
            let clock = super::ClockConventions {
                picture: super::profile_picture(pattern, true).unwrap(),
                twenty_four_hour: !pattern.contains('a'),
                leading_zero: true,
                marker_first: false,
                designators: ["AM".into(), "PM".into()],
            };
            for (hour, expected) in [(0, midnight), (12, noon)] {
                let time = chrono::NaiveTime::from_hms_opt(hour, 15, 0).unwrap();
                assert_eq!(clock.format_picture(time).as_deref(), Some(expected));
                assert_eq!(clock.parse_picture(expected), Some(time));
            }
            assert_eq!(clock.parse_picture(invalid), None);
        }
    }

    #[test]
    fn reads_native_vba_date_clock_and_currency_conventions_for_remaining_macos_locales() {
        let program = parse_module(
            r#"
Sub Main()
    Dim value As Date
    Dim money As String
    value = #2/9/2024 4:05:06 PM#
    Debug.Print Format$(value, "Short Date")
    Debug.Print Format$(value, "Medium Date")
    Debug.Print CDate(Format$(value, "Medium Date")) = DateValue(value)
    Debug.Print Format$(value, "Long Date")
    Debug.Print Format$(value, "Long Time")
    money = Format$(1234567.5, "Currency")
    Debug.Print money
    Debug.Print CCur(money) = 1234567.5@
    Debug.Print Weekday(value, vbUseSystem)
End Sub
"#,
        )
        .unwrap();
        for (id, expected) in [
            (
                "ru-RU",
                [
                    "09.02.2024",
                    "9 февр. 2024\u{202f}г.",
                    "True",
                    "пятница, 9 февраля 2024\u{202f}г.",
                    "16:05:06",
                    "1\u{a0}234\u{a0}567,50\u{a0}₽",
                    "True",
                    "5",
                ],
            ),
            (
                "pl-PL",
                [
                    "9.02.2024",
                    "9 lut 2024",
                    "True",
                    "piątek, 9 lutego 2024",
                    "16:05:06",
                    "1\u{a0}234\u{a0}567,50\u{a0}zł",
                    "True",
                    "5",
                ],
            ),
            (
                "en-IN",
                [
                    "09/02/24",
                    "9 Feb 2024",
                    "True",
                    "Friday, 9 February 2024",
                    "4:05:06\u{202f}PM",
                    "₹12,34,567.50",
                    "True",
                    "6",
                ],
            ),
        ] {
            let result = program
                .load()
                .unwrap()
                .invoke_with_host("Main", &[], &mut LocaleHost(id))
                .unwrap();
            assert_eq!(result.immediate_output, expected, "{id}");
        }
    }

    #[test]
    fn narrow_fields_use_native_symbols_without_abbreviating_hijri_months() {
        let date = chrono::NaiveDate::from_ymd_opt(2024, 2, 9).unwrap();
        let locale = "en-US".parse().unwrap();
        let mut regional = super::super::Regional::from_locale(Some(&locale));
        regional.overrides = Some(super::conventions(&locale).unwrap());
        let picture = super::profile_picture("EEEEE MMMMM / ccccc LLLLL", false).unwrap();
        assert_eq!(picture, "ddddd MMMMM / ccccc LLLLL");
        assert_eq!(regional.format_profile_date(date, &picture).unwrap(), "F F / F F");
        regional.hijri = Some(0);
        let (_, month, _) = crate::hijri::parts(date, 0).unwrap();
        let name = regional.month_name(month, false);
        assert_eq!(regional.format_profile_date(date, "MMMMM LLLLL").unwrap(), format!("{name} {name}"));
    }

    #[test]
    fn narrow_dates_reject_ambiguous_months_and_respect_the_symbol_set() {
        let locale = "en-US".parse().unwrap();
        let mut regional = super::super::Regional::from_locale(Some(&locale));
        let mut settings = super::conventions(&locale).unwrap();
        settings.medium_date_pattern = Some(String::from("MMMMM d yyyy").into());
        settings.narrow_months[1][1] = "Standalone".into();
        regional.overrides = Some(settings);
        assert_eq!(regional.parse_profile_date("F 9 2024"), Some((2024, 2, 9)));
        assert_eq!(regional.parse_profile_date("J 9 2024"), None);
        assert_eq!(regional.parse_profile_date("Standalone 9 2024"), None);
        regional.overrides.as_mut().unwrap().medium_date_pattern =
            Some(String::from("LLLLL d yyyy").into());
        let rendered = regional.format_medium_date_parts(2024, 2, 9, false);
        assert_eq!(rendered, "Standalone 9 2024");
        assert_eq!(regional.parse_profile_date(&rendered), Some((2024, 2, 9)));
        regional.hijri = Some(0);
        let rendered = regional.format_medium_date_parts(1445, 12, 9, false);
        assert_eq!(regional.parse_profile_date(&rendered), Some((1445, 12, 9)));
    }

    #[test]
    fn preserves_standalone_month_fields_in_regional_date_pictures() {
        let date = chrono::NaiveDate::from_ymd_opt(2024, 2, 9).unwrap();
        let serial = crate::date::parse("2/9/2024").unwrap();
        for (id, contextual, standalone) in
            [("ru-RU", "февраля", "февраль"), ("pl-PL", "lutego", "luty")]
        {
            let locale = id.parse().unwrap();
            let mut regional = super::super::Regional::from_locale(Some(&locale));
            assert_eq!(
                regional.format_profile_date(date, "d MMMM yyyy").unwrap(),
                format!("9 {contextual} 2024"),
                "{id}"
            );
            assert_eq!(
                regional.format_profile_date(date, "LLLL yyyy").unwrap(),
                format!("{standalone} 2024"),
                "{id}"
            );
            let name = &regional.overrides.as_ref().unwrap().alternative_months[1][1];
            assert!(!name.is_empty());
            assert_eq!(
                regional.format_profile_date(date, "LLL").as_ref(),
                Some(name)
            );
            let picture = super::profile_picture("d 'day of' LLLL yyyy", false).unwrap();
            regional.overrides.as_mut().unwrap().date_patterns[0] = picture.into();
            let text = regional.format_date(date, false).unwrap();
            assert_eq!(text, format!("9 day of {standalone} 2024"));
            assert_eq!(crate::date::parse_localized(&text, &regional), Ok(serial));
        }
    }

    #[test]
    fn gregorian_era_profiles_keep_the_native_long_date_and_other_fields() {
        let program = parse_module(
            r#"
Sub Main()
    Debug.Print Format$(#2/9/2024#, "Long Date")
    Debug.Print CDate(Format$(#2/9/2024#, "Medium Date")) = #2/9/2024#
End Sub
"#,
        ).unwrap();
        for (id, expected) in [
            ("th-TH", "วันศุกร์ที่ 9 กุมภาพันธ์ ค.ศ. 2024"),
            ("tig-ER", "ጅምዓት፡ 09 ፌብሩወሪ ዮም 2024 ዓ/ም"),
            ("byn-ER", "ኣርብ፡ 09 ካብኽብቲ ግርጋ 2024 ኣድ"),
        ] {
            let result = program.load().unwrap()
                .invoke_with_host("Main", &[], &mut LocaleHost(id)).unwrap();
            assert_eq!(result.immediate_output, [expected, "True"], "{id}");
        }
    }

    #[test]
    fn custom_month_pictures_follow_the_day_context() {
        let program = parse_module(
            r#"
Sub Main()
    Debug.Print Format$(#2/9/2024#, "mmmm yyyy")
    Debug.Print Format$(#2/9/2024#, "d mmmm yyyy")
    Debug.Print Format$(#2/9/2024#, "mmmm d")
    Debug.Print Format$(#2/9/2024#, "mmmm ""d""")
End Sub
"#,
        )
        .unwrap();
        for (id, contextual, standalone) in
            [("ru-RU", "февраля", "февраль"), ("pl-PL", "lutego", "luty")]
        {
            let result = program
                .load()
                .unwrap()
                .invoke_with_host("Main", &[], &mut LocaleHost(id))
                .unwrap();
            assert_eq!(
                result.immediate_output,
                [
                    format!("{standalone} 2024"),
                    format!("9 {contextual} 2024"),
                    format!("{contextual} 9"),
                    format!("{standalone} d"),
                ],
                "{id}"
            );
        }
    }

    #[test]
    fn custom_date_pictures_round_trip_compound_month_names() {
        let program = parse_module(r#"
Sub Main()
    Dim stamp As Date, label As String
    stamp = #9/19/2024#
    label = Format$(stamp, "d mmmm yyyy")
    Debug.Print label, CDate(label) = stamp, DateValue(label) = stamp
    Debug.Print IsDate("19 extra " & MonthName(9) & " 2024")
End Sub
"#).unwrap();
        for locale in ["ga-IE", "vi-VN"] {
            let result = program.load().unwrap()
                .invoke_with_host("Main", &[], &mut LocaleHost(locale)).unwrap();
            let line = &result.immediate_output[0];
            assert!(line.ends_with("\tTrue\tTrue"), "{locale}: {line}");
            assert!(line.split('\t').next().unwrap().split_whitespace().count() >= 4, "{line}");
            assert_eq!(result.immediate_output[1], "False");
        }
    }

    #[test]
    fn vba_dates_accept_contextual_and_standalone_month_names() {
        let program = parse_module(
            r#"
Sub Main(ByVal contextual As String, ByVal standalone As String, ByVal weekday As String)
    Dim dayValue As Date
    dayValue = #2/9/2024#
    Debug.Print DateValue("9 " & contextual & " 2024") = dayValue
    Debug.Print CDate("9 " & standalone & " 2024") = dayValue
    On Error Resume Next
    dayValue = CDate(weekday & ", 9 " & contextual & " 2024")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap();
        for (locale, contextual, standalone, weekday) in [
            ("ru-RU", "февраля", "ФЕВРАЛЬ", "пятница"),
            ("pl-PL", "lutego", "LUTY", "piątek"),
        ] {
            let arguments = [contextual, standalone, weekday].map(|text| Value::Text(text.into()));
            let result = program
                .load()
                .unwrap()
                .invoke_with_host("Main", &arguments, &mut LocaleHost(locale))
                .unwrap();
            assert_eq!(result.immediate_output, ["True", "True", "13"], "{locale}");
        }
    }
}
