// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use chrono::{Datelike, NaiveDate};
use icu_locale_core::Locale;
use windows::{
    Win32::Foundation::SYSTEMTIME,
    Win32::Globalization::{
        CAL_GREGORIAN, CAL_ITWODIGITYEARMAX, CAL_JAPAN, CAL_RETURN_NUMBER, CAL_TAIWAN,
        DATE_LONGDATE, DATE_SHORTDATE, DATE_USE_ALT_CALENDAR, ENUM_DATE_FORMATS_FLAGS,
        GetCalendarInfoEx, GetDateFormatEx,
        GetLocaleInfoEx, LOCALE_ICALENDARTYPE,
        LOCALE_ICURRDIGITS, LOCALE_ICURRENCY, LOCALE_IDATE, LOCALE_IDIGITS, LOCALE_IFIRSTDAYOFWEEK,
        LOCALE_ILZERO, LOCALE_INEGCURR, LOCALE_INEGNUMBER, LOCALE_SNEGATIVESIGN,
        LOCALE_IFIRSTWEEKOFYEAR, LOCALE_ITIME, LOCALE_ITIMEMARKPOSN, LOCALE_ITLZERO, LOCALE_S1159,
        LOCALE_S2359, LOCALE_SABBREVDAYNAME1, LOCALE_SABBREVMONTHNAME1, LOCALE_SCURRENCY,
        LOCALE_SDATE, LOCALE_SDAYNAME1, LOCALE_SDECIMAL, LOCALE_SGROUPING, LOCALE_SLONGDATE,
        LOCALE_SMONDECIMALSEP, LOCALE_SMONGROUPING, LOCALE_SMONTHNAME1, LOCALE_SMONTHOUSANDSEP,
        LOCALE_SSHORTDATE, LOCALE_STHOUSAND, LOCALE_STIME, LOCALE_STIMEFORMAT,
        LOCALE_RETURN_GENITIVE_NAMES, LOCALE_INEGATIVEPERCENT, LOCALE_IPOSITIVEPERCENT, LOCALE_SPERCENT,
    },
    core::PCWSTR,
};

use super::{ClockConventions, DateOrder, DigitGrouping, LocaleConventions, Separators};

pub(super) fn boolean_picture(enabled: bool, style: &str) -> Option<String> {
    use windows::{
        Win32::System::{
            Ole::{VarFormat, VARFORMAT_FIRST_DAY_SYSTEMDEFAULT, VARFORMAT_FIRST_WEEK_SYSTEMDEFAULT,
                VAR_FORMAT_NOSUBSTITUTE},
            Variant::{VARIANT, VT_I4},
        },
        core::w,
    };
    let picture = match style {
        "yes/no" => w!("Yes/No"),
        "true/false" => w!("True/False"),
        "on/off" => w!("On/Off"),
        _ => return None,
    };
    let mut value = VARIANT::default();
    // A scalar Long uses the VBA Boolean numeric representation and has
    // no owned pointers. Pass only the three fixed Automation pictures.
    let rendered = unsafe {
        let data = &mut *value.Anonymous.Anonymous;
        data.vt = VT_I4;
        data.Anonymous.lVal = if enabled { -1 } else { 0 };
        VarFormat(
            &value, picture, VARFORMAT_FIRST_DAY_SYSTEMDEFAULT,
            VARFORMAT_FIRST_WEEK_SYSTEMDEFAULT, VAR_FORMAT_NOSUBSTITUTE,
        )
    }.ok()?;
    let result = String::from_utf16(&rendered).ok()?;
    (!result.is_empty() && !result.eq_ignore_ascii_case(style)).then_some(result)
}

fn render_date(
    serial: f64,
    hijri: bool,
    picture: &[u16],
    first_day: i32,
    first_week: i32,
) -> Option<Vec<u16>> {
    use windows::{
        Win32::System::{
            Ole::{VarFormat, VARFORMAT_FIRST_DAY, VARFORMAT_FIRST_WEEK, VAR_CALENDAR_HIJRI,
                VAR_FORMAT_NOSUBSTITUTE},
            Variant::{VARIANT, VT_DATE},
        },
        core::PCWSTR,
    };
    if picture.is_empty() || picture.len() > 257 || picture.contains(&0) {
        return None;
    }
    let mut terminated = picture.to_vec();
    terminated.push(0);
    let mut value = VARIANT::default();
    // The scalar DATE owns no pointers. The terminated format lives across
    // the call and the returned BSTR is released after copying its code units.
    let rendered = unsafe {
        let data = &mut *value.Anonymous.Anonymous;
        data.vt = VT_DATE;
        data.Anonymous.date = serial;
        VarFormat(
            &value, PCWSTR(terminated.as_ptr()), VARFORMAT_FIRST_DAY(first_day),
            VARFORMAT_FIRST_WEEK(first_week),
            VAR_FORMAT_NOSUBSTITUTE | if hijri { VAR_CALENDAR_HIJRI } else { 0 },
        )
    }.ok()?;
    Some(rendered.to_vec())
}

pub(super) fn medium_date(serial: f64, hijri: bool) -> Option<String> {
    let picture = "Medium Date".encode_utf16().collect::<Vec<_>>();
    let rendered = render_date(serial, hijri, &picture, 0, 0)?;
    let result = String::from_utf16(&rendered).ok()?;
    (!result.is_empty() && !result.eq_ignore_ascii_case("Medium Date")).then_some(result)
}

pub(super) fn date_picture(
    serial: f64, hijri: bool, picture: &[u16], first_day: u32, min_days: u32,
) -> Option<Vec<u16>> {
    // The interpreter numbers Sunday as zero. Automation numbers Monday as one.
    let day = match first_day { 0 => 7, 1..=6 => first_day as i32, _ => return None };
    let week = match min_days { 1 => 1, 4 => 2, 7 => 3, _ => return None };
    let result = render_date(serial, hijri, picture, day, week)?;
    // An unchanged unknown format is not evidence of support.
    (!result.is_empty() && result != picture).then_some(result)
}

pub(super) fn hijri_adjustment() -> i8 {
    use windows::{
        Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW},
        core::w,
    };

    let mut value = [0_u16; 32];
    let mut bytes = size_of_val(&value) as u32;
    // The fixed buffer and reported size describe writable UTF-16 storage.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Control Panel\International"),
            w!("AddHijriDate"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.is_err() {
        return 0;
    }
    let length = value
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(value.len());
    let Ok(value) = String::from_utf16(&value[..length]) else {
        return 0;
    };
    parse_hijri_adjustment(&value)
}

fn parse_hijri_adjustment(value: &str) -> i8 {
    match value.to_ascii_lowercase().as_str() {
        "addhijridate-2" => -2,
        "addhijridate" | "addhijridate-1" => -1,
        "addhijridate+1" => 1,
        "addhijridate+2" => 2,
        _ => 0,
    }
}

pub(super) struct EraCalendar {
    locale_name: Option<Vec<u16>>,
}

impl EraCalendar {
    pub(super) fn format(&self, date: NaiveDate, long: bool) -> Option<String> {
        // limit-ok: length returned by Win32 GetDateFormatEx for a single formatted date
        let locale = self.locale_name.as_ref()
            .map_or_else(PCWSTR::null, |name| PCWSTR::from_raw(name.as_ptr()));
        let date = SYSTEMTIME {
            wYear: u16::try_from(date.year()).ok()?,
            wMonth: date.month() as u16,
            wDay: date.day() as u16,
            ..Default::default()
        };
        let format = if long { DATE_LONGDATE } else { DATE_SHORTDATE };
        let flags = ENUM_DATE_FORMATS_FLAGS(DATE_USE_ALT_CALENDAR.0 | format.0);
        // The date and locale storage stay alive across both calls. The reported
        // length includes the terminator, and the caller owns the output buffer.
        let length = unsafe { GetDateFormatEx(locale, flags, Some(&date), PCWSTR::null(), None, PCWSTR::null()) };
        if !(2..=1024).contains(&length) {
            return None;
        }
        let mut output = vec![0; length as usize];
        let written = unsafe {
            GetDateFormatEx(locale, flags, Some(&date), PCWSTR::null(), Some(&mut output), PCWSTR::null())
        };
        if written != length || output.pop() != Some(0) {
            return None;
        }
        String::from_utf16(&output).ok()
    }
}

pub(super) fn conventions(locale: Option<&Locale>) -> Option<LocaleConventions> {
    let locale_name = locale.map(|locale| {
        locale
            .id
            .to_string()
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>()
    });
    let name = locale_name
        .as_ref()
        .map_or_else(PCWSTR::null, |name| PCWSTR::from_raw(name.as_ptr()));
    let text = |kind| locale_text(name, kind);
    let currency_arrangement = text(LOCALE_ICURRENCY)?.parse::<u8>().ok()?;
    let currency_digits = text(LOCALE_ICURRDIGITS)?.parse::<u32>().ok()?.min(28);
    let date_order = match text(LOCALE_IDATE)?.as_str() {
        "1" => DateOrder::DayMonthYear,
        "2" => DateOrder::YearMonthDay,
        _ => DateOrder::MonthDayYear,
    };
    let week_rules = (|| {
        let monday_index = text(LOCALE_IFIRSTDAYOFWEEK)?.parse::<u32>().ok()?;
        let week_mode = text(LOCALE_IFIRSTWEEKOFYEAR)?.parse::<usize>().ok()?;
        let minimum_days = *[1, 7, 4].get(week_mode)?;
        (monday_index < 7).then_some(((monday_index + 1) % 7, minimum_days))
    })();
    let months = [LOCALE_SMONTHNAME1, LOCALE_SABBREVMONTHNAME1]
        .map(|base| std::array::from_fn(|month| text(base + month as u32).unwrap_or_default()));
    let alternative_months = [LOCALE_SMONTHNAME1, LOCALE_SABBREVMONTHNAME1].map(|base| {
        std::array::from_fn(|month| {
            text((base + month as u32) | LOCALE_RETURN_GENITIVE_NAMES).unwrap_or_default()
        })
    });
    let weekdays = [LOCALE_SDAYNAME1, LOCALE_SABBREVDAYNAME1].map(|base| {
        // Windows counts from Monday. The VBA runtime indexes Sunday first.
        std::array::from_fn(|day| text(base + (day as u32 + 6) % 7).unwrap_or_default())
    });
    let era_calendar = text(LOCALE_ICALENDARTYPE)
        .and_then(|calendar| calendar.parse::<u32>().ok())
        .filter(|calendar| matches!(*calendar, CAL_JAPAN | CAL_TAIWAN))
        .map(|_| EraCalendar { locale_name: locale_name.clone() });
    Some(LocaleConventions {
        system_profile: locale.is_none(),
        number: separators(
            text(LOCALE_SDECIMAL)?,
            text(LOCALE_STHOUSAND)?,
            text(LOCALE_SGROUPING)?,
        )?,
        money: separators(
            text(LOCALE_SMONDECIMALSEP)?,
            text(LOCALE_SMONTHOUSANDSEP)?,
            text(LOCALE_SMONGROUPING)?,
        )?,
        currency_symbol: text(LOCALE_SCURRENCY)?,
        currency_digits,
        number_digits: text(LOCALE_IDIGITS).and_then(|digits| digits.parse::<u32>().ok()).unwrap_or(2).min(99),
        number_leading_zero: text(LOCALE_ILZERO).as_deref() != Some("0"),
        number_negative: text(LOCALE_INEGNUMBER).and_then(|pattern| pattern.parse().ok()),
        percent_affixes: None,
        percent_positive: text(LOCALE_IPOSITIVEPERCENT).and_then(|pattern| pattern.parse().ok()),
        percent_negative: text(LOCALE_INEGATIVEPERCENT).and_then(|pattern| pattern.parse().ok()),
        percent_symbol: text(LOCALE_SPERCENT).filter(|symbol| !symbol.is_empty()).unwrap_or_else(|| "%".into()),
        currency_negative: text(LOCALE_INEGCURR).and_then(|pattern| pattern.parse().ok()),
        negative_sign: text(LOCALE_SNEGATIVESIGN).filter(|sign| !sign.is_empty()).unwrap_or_else(|| "-".into()),
        currency_suffix: currency_arrangement & 1 != 0,
        currency_space: (currency_arrangement & 2 != 0).then_some(' '),
        date_order,
        date_patterns: [LOCALE_SSHORTDATE, LOCALE_SLONGDATE]
            .map(|kind| text(kind).unwrap_or_default().into()),
        era_calendar,
        two_digit_year_max: two_digit_year_max(name),
        date_separator: text(LOCALE_SDATE)
            .filter(|separator| !separator.is_empty())
            .unwrap_or_else(|| "/".into()),
        time_separator: text(LOCALE_STIME)
            .filter(|separator| !separator.is_empty())
            .unwrap_or_else(|| ":".into()),
        clock: match text(LOCALE_ITIME).as_deref() {
            Some(mode @ ("0" | "1")) => Some(ClockConventions {
                picture: text(LOCALE_STIMEFORMAT).unwrap_or_default(),
                twenty_four_hour: mode == "1",
                leading_zero: text(LOCALE_ITLZERO).as_deref() == Some("1"),
                marker_first: text(LOCALE_ITIMEMARKPOSN).as_deref() == Some("1"),
                designators: [LOCALE_S1159, LOCALE_S2359]
                    .map(|kind| text(kind).unwrap_or_default()),
            }),
            _ => None,
        },
        months,
        alternative_months,
        alternative_months_are_genitive: true,
        weekdays,
        week_rules,
    })
}

fn two_digit_year_max(locale: PCWSTR) -> Option<i32> {
    let mut year = 0u32;
    // The number flag writes only to the 32-bit numeric result. The locale
    // pointer is null for the user profile or points to a UTF-16 name.
    let read = unsafe {
        GetCalendarInfoEx(
            locale,
            CAL_GREGORIAN,
            PCWSTR::null(),
            CAL_ITWODIGITYEARMAX | CAL_RETURN_NUMBER,
            None,
            Some(&mut year),
        )
    };
    (read > 0 && (99..=9999).contains(&year)).then_some(year as i32)
}

pub(super) fn worksheet_international(index: i32) -> Option<crate::value::Value> {
    use crate::value::Value;
    use windows::Win32::Globalization::{
        LOCALE_ICOUNTRY, LOCALE_IDIGITS, LOCALE_ILZERO, LOCALE_IMEASURE, LOCALE_INEGCURR, LOCALE_SLIST,
    };

    let setting = |kind| locale_text(PCWSTR::null(), kind);
    Some(match index {
        2 => Value::Long(setting(LOCALE_ICOUNTRY)?.parse().ok()?),
        5 => Value::Text(setting(LOCALE_SLIST)?),
        28 | 38 => {
            let pattern = setting(LOCALE_INEGCURR)?.parse::<usize>().ok()?;
            let style = *[0, 1, 2, 3, 0, 1, 2, 3, 1, 1, 3, 3, 2, 2, 0, 0].get(pattern)?;
            if index == 28 { Value::Long(style) } else { Value::Boolean(style != 0) }
        }
        29 => Value::Long(setting(LOCALE_IDIGITS)?.parse().ok()?),
        35 => Value::Boolean(setting(LOCALE_IMEASURE)?.as_str() == "0"),
        40 => Value::Boolean(setting(LOCALE_ILZERO)?.as_str() == "1"),
        _ => return None,
    })
}

fn locale_text(name: PCWSTR, kind: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    // SAFETY: name is null or points to a NUL-terminated string owned by the caller.
    // The API receives a writable buffer and its length from the slice.
    let length = unsafe { GetLocaleInfoEx(name, kind, Some(&mut buffer)) };
    let length = usize::try_from(length.checked_sub(1)?).ok()?;
    String::from_utf16(buffer.get(..length)?).ok()
}

fn separators(decimal: String, group: String, grouping: String) -> Option<Separators> {
    let grouping = DigitGrouping::parse(&grouping)?;
    if decimal.is_empty() {
        return None;
    }
    Some(Separators {
        decimal: decimal.into(),
        group: (!group.is_empty() && grouping.widths[0] != 0).then_some(group.into()),
        grouping,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_japanese_dates_on_both_sides_of_an_era_boundary() {
        let calendar = super::EraCalendar {
            locale_name: Some("ja-JP".encode_utf16().chain([0]).collect()),
        };
        let date = |month, day| super::NaiveDate::from_ymd_opt(2019, month, day).unwrap();
        let before = calendar.format(date(4, 30), true).unwrap();
        let after = calendar.format(date(5, 1), true).unwrap();
        assert!(before.contains("平成"), "{before}");
        assert!(after.contains("令和"), "{after}");
    }

    #[test]
    fn accepts_the_documented_hijri_adjustment_values() {
        for (value, offset) in [
            ("", 0),
            ("unknown", 0),
            ("AddHijriDate-3", 0),
            ("AddHijriDate-2", -2),
            ("AddHijriDate", -1),
            ("AddHijriDate-1", -1),
            ("addhijridate+1", 1),
            ("AddHijriDate+2", 2),
        ] {
            assert_eq!(parse_hijri_adjustment(value), offset);
        }
    }

    #[test]
    fn boolean_pictures_respect_the_profile_boundary() {
        let explicit = "es-ES".parse().unwrap();
        let regional = super::super::Regional::from_locale(Some(&explicit));
        let system = super::super::Regional::from_system_locale(None);
        for style in ["yes/no", "true/false", "on/off"] {
            assert_eq!(regional.system_boolean_picture(true, style), None);
            let yes = super::boolean_picture(true, style).unwrap();
            let no = super::boolean_picture(false, style).unwrap();
            assert_ne!(yes, no);
            assert_eq!(system.system_boolean_picture(true, style), Some(yes));
            assert_eq!(system.system_boolean_picture(false, style), Some(no));
        }
        assert_eq!(system.system_boolean_picture(false, "custom"), None);
    }

    #[test]
    fn vba_native_date_pictures_reject_truncation_and_foreign_profiles() {
        let explicit = "es-ES".parse().unwrap();
        let regional = super::super::Regional::from_locale(Some(&explicit));
        let picture = "yyyy-mm-dd".encode_utf16().collect::<Vec<_>>();
        assert_eq!(regional.system_date_picture(45000., &picture, 0, 1), None);
        let result = super::date_picture(45000., false, &picture, 0, 1).unwrap();
        assert_eq!(String::from_utf16(&result).unwrap(), "2023-03-15");
        for bad in [vec![], vec![121, 0, 121], vec![121; 258]] {
            assert!(super::date_picture(45000., false, &bad, 0, 1).is_none());
        }
        assert!(super::date_picture(45000., false, &picture, 7, 1).is_none());
        assert!(super::date_picture(45000., false, &picture, 0, 6).is_none());
    }

    #[test]
    fn medium_date_uses_automation_only_for_the_system_profile() {
        let explicit = "es-ES".parse().unwrap();
        let regional = super::super::Regional::from_locale(Some(&explicit));
        assert_eq!(regional.system_medium_date(45_000.0), None);
        let system = super::super::Regional::from_system_locale(None);
        for serial in [2.0, 45_000.0, 45_001.0] {
            let native = super::medium_date(serial, false).unwrap();
            assert_eq!(crate::date::format_medium_date(serial, &system, true).unwrap(), native);
        }
        assert_ne!(system.system_medium_date(45_000.0), system.system_medium_date(45_001.0));
    }

    #[test]
    fn reads_spanish_names_and_week_rules_from_windows() {
        let locale = "es-ES".parse().unwrap();
        let conventions = conventions(Some(&locale)).unwrap();
        assert_eq!(conventions.months[0][0], "enero");
        assert_eq!(conventions.months[0][11], "diciembre");
        assert_eq!(conventions.weekdays[0][0], "domingo");
        assert_eq!(conventions.weekdays[0][1], "lunes");
        assert_eq!(conventions.week_rules, Some((1, 4)));
    }

    #[test]
    fn reads_ukrainian_standalone_and_genitive_months_from_windows() {
        let locale = "uk-UA".parse().unwrap();
        let regional = super::super::Regional::from_locale(Some(&locale));
        assert_eq!(regional.localized_month("СІЧЕНЬ"), Some(1));
        assert_eq!(regional.localized_month("січня"), Some(1));
        assert_eq!(regional.localized_month("січенько"), None);
        let date = NaiveDate::from_ymd_opt(2024, 1, 5).unwrap();
        assert_eq!(
            regional.format_profile_date(date, "d MMMM").unwrap(),
            "5 січня"
        );
        assert_eq!(
            regional
                .format_profile_date(date, "MMMM")
                .unwrap()
                .to_lowercase(),
            "січень"
        );
    }
}
