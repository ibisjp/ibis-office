// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::borrow::Cow;

use chrono::{DateTime, Datelike, Days, Local, Months, NaiveDate, NaiveTime, TimeDelta, Timelike};

use crate::regional::{DateOrder, Regional};
use crate::value::{Fault, MISMATCH, OVERFLOW, Value};

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(1899, 12, 30).expect("valid Automation epoch")
}

const SECONDS_PER_DAY: f64 = 86_400.;

pub(crate) fn system_clock() -> (i32, f64) {
    let now = Local::now().naive_local();
    let days = now.date().signed_duration_since(epoch()).num_days() as i32;
    let time = now.time();
    let seconds = f64::from(time.num_seconds_from_midnight()) + f64::from(time.nanosecond()) / 1e9;
    (days, seconds.min(86_399.999_999_999))
}

pub(crate) fn from_system_time(time: std::time::SystemTime) -> Result<f64, Fault> {
    let difference = |duration| TimeDelta::from_std(duration).map_err(|_| OVERFLOW);
    let utc = match time.duration_since(std::time::SystemTime::UNIX_EPOCH) {
        Ok(duration) => DateTime::UNIX_EPOCH.checked_add_signed(difference(duration)?),
        Err(error) => DateTime::UNIX_EPOCH.checked_sub_signed(difference(error.duration())?),
    }
    .filter(|utc| (99..=10_000).contains(&utc.year()))
    .ok_or(OVERFLOW)?;
    let local = utc.with_timezone(&Local);
    date_serial(local.date_naive(), local.time())
}

pub(crate) fn from_iso_document_date(text: &str) -> Option<f64> {
    let text = text.trim();
    if let Ok(date) = DateTime::parse_from_rfc3339(text) {
        let utc = date.naive_utc();
        return date_serial(utc.date(), utc.time()).ok();
    }
    if let Ok(date) = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f") {
        return date_serial(date.date(), date.time()).ok();
    }
    let date = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    date_serial(date, NaiveTime::MIN).ok()
}

pub(crate) fn to_iso_document_date(serial: f64) -> Option<String> {
    const TICKS_PER_DAY: f64 = SECONDS_PER_DAY * 10_000_000.;
    let ticks = (serial.fract().abs() * TICKS_PER_DAY).round().min(TICKS_PER_DAY - 1.) as i64;
    let midnight = calendar_day(serial).ok()?.and_time(NaiveTime::MIN);
    let date = midnight.checked_add_signed(TimeDelta::nanoseconds(ticks * 100))?;
    Some(date.format("%Y-%m-%dT%H:%M:%S%.fZ").to_string())
}

pub(crate) fn validate(serial: f64) -> Result<f64, Fault> {
    if serial > -657_435. && serial < 2_958_466. {
        Ok(serial)
    } else {
        Err(OVERFLOW)
    }
}

fn date_serial(date: NaiveDate, time: NaiveTime) -> Result<f64, Fault> {
    let days = date.signed_duration_since(epoch()).num_days();
    let seconds = f64::from(time.num_seconds_from_midnight()) + f64::from(time.nanosecond()) / 1e9;
    let fraction = seconds / SECONDS_PER_DAY;
    validate(days as f64 + if days < 0 { -fraction } else { fraction })
}

fn year_value(year: i32, window_end: i32) -> i32 {
    if (0..=99).contains(&year) {
        window_end - (window_end - year).rem_euclid(100)
    } else {
        year
    }
}

fn named_month(text: &str) -> Option<i32> {
    let text = text.to_ascii_lowercase();
    let months = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    months
        .iter()
        .position(|month| text == *month || text == month[..3])
        .map(|index| index as i32 + 1)
}

fn normalize_separator<'a>(
    text: &'a str,
    separator: Option<&str>,
    standard: &str,
) -> (Cow<'a, str>, Option<char>) {
    let Some(separator) = separator.filter(|separator| !separator.is_empty()) else {
        return (Cow::Borrowed(text), None);
    };
    if separator.chars().nth(1).is_none() {
        return (Cow::Borrowed(text), separator.chars().next());
    }
    let text = if text.contains(separator) {
        Cow::Owned(text.replace(separator, standard))
    } else {
        Cow::Borrowed(text)
    };
    (text, None)
}

fn parse_date(
    text: &str,
    order: DateOrder,
    regional: Option<&Regional>,
    today: impl FnOnce() -> Option<NaiveDate>,
) -> Result<Option<NaiveDate>, Fault> {
    if let Some(regional) = regional
        && let Some((year, month, day)) = regional.parse_profile_date(text)
    {
        return calendar_date(
            year_value(year, regional.two_digit_year_max()),
            month,
            day,
            regional.hijri,
        )
        .map(Some)
        .ok_or(MISMATCH);
    }
    Ok(parse_separated_date(text, order, regional, today))
}

fn parse_separated_date(
    text: &str,
    order: DateOrder,
    regional: Option<&Regional>,
    today: impl FnOnce() -> Option<NaiveDate>,
) -> Option<NaiveDate> {
    let normalized;
    let text = if regional.is_some_and(Regional::uses_korean_date_syntax)
        && ['년', '월', '일'].iter().all(|&unit| text.contains(unit))
    {
        normalized = text.replace(['년', '월'], "/").replace('일', " ");
        normalized.trim()
    } else if regional.is_some()
        && matches!(order, DateOrder::YearMonthDay)
        && text.contains(['年', '月', '日'])
    {
        normalized = text.replace(['年', '月'], "/").replace('日', " ");
        normalized.trim()
    } else {
        text
    };
    let adjustment = regional.and_then(|regional| regional.hijri);
    let text = if regional.is_some_and(Regional::uses_korean_date_syntax)
        && text.matches('.').count() == 3
    {
        text.strip_suffix('.').unwrap_or(text).trim_end()
    } else {
        text
    };
    let hijri = adjustment.is_some();
    let window_end = regional.map_or(2029, Regional::two_digit_year_max);
    let (text, regional_separator) =
        normalize_separator(text, regional.map(Regional::date_separator), "/");
    let dots = regional_separator == Some('.') && !text.chars().any(char::is_alphabetic);
    let punctuation = |ch| {
        matches!(ch, '/' | '-' | ',')
            || if ch == '.' {
                dots
            } else {
                regional_separator == Some(ch)
            }
    };
    let separator = |ch: char| ch.is_whitespace() || punctuation(ch);
    if text.starts_with(punctuation) || text.ends_with(punctuation) {
        return None;
    }
    let mut punctuation = false;
    for ch in text.chars() {
        if !separator(ch) {
            punctuation = false;
        } else if !ch.is_whitespace() {
            if punctuation {
                return None;
            }
            punctuation = true;
        }
    }
    // Native month symbols can contain words or digits (e.g. tháng 2).
    // The two numeric fields still have to be the day and the year.
    let max_parts = if regional.is_some() { 6 } else { 3 };
    let parts = text
        .split(separator)
        .filter(|part| !part.is_empty() && !regional.is_some_and(|r| r.date_connective(part)))
        .take(max_parts + 1)
        .collect::<Vec<_>>();
    if !(2..=max_parts).contains(&parts.len()) {
        return None;
    }
    if dots && text.contains('.') && parts.len() == 2 && parts.iter().any(|part| part.len() > 2) {
        return None;
    }
    let current_year = || {
        let today = today()?;
        if let Some(adjustment) = adjustment {
            Some(crate::hijri::parts(today, adjustment)?.0)
        } else {
            Some(today.year())
        }
    };
    let candidate = |year: i32, month: i32, day: i32| {
        calendar_date(
            year_value(year, window_end),
            u32::try_from(month).ok()?,
            u32::try_from(day).ok()?,
            adjustment,
        )
    };
    let mut named = None;
    let mut numbers = Vec::new();
    let mut ordinal_day = false;
    let mut remaining = parts.as_slice();
    while let [part, tail @ ..] = remaining {
        let ordinal = if remaining.len() == parts.len()
            && matches!(order, DateOrder::DayMonthYear)
            && regional_separator == Some('.')
            && tail
                .first()
                .is_some_and(|part| part.chars().any(char::is_alphabetic))
        {
            part.strip_suffix('.')
        } else {
            None
        };
        remaining = if let Ok(number) = ordinal.unwrap_or(part).parse::<i32>() {
            numbers.push(number);
            ordinal_day |= ordinal.is_some();
            tail
        } else if named.is_some() {
            return None;
        } else if hijri {
            let (month, consumed) = (1..=remaining.len().min(3)).rev().find_map(|count| {
                crate::hijri::named_month(&remaining[..count].join(" ")).map(|month| (month, count))
            })?;
            named = Some(month);
            &remaining[consumed..]
        } else {
            let compound = regional.and_then(|profile| {
                (2..=remaining.len().min(4)).rev().find_map(|count| {
                    // Preserve punctuation inside native labels, but do not
                    // accept an unrelated date delimiter in place of a space.
                    let first = part.as_ptr().addr().checked_sub(text.as_ptr().addr())?;
                    let last = remaining[count - 1];
                    let end = last.as_ptr().addr().checked_sub(text.as_ptr().addr())? + last.len();
                    let label = text.get(first..end).filter(|s| s.len() <= 256)?;
                    profile.localized_month(label).map(|month| (month, count))
                })
            });
            let (month, used) = compound.or_else(|| {
                regional.and_then(|regional| regional.localized_month(part))
                    .or_else(|| named_month(part)).map(|month| (month, 1))
            })?;
            named = Some(month);
            &remaining[used..]
        };
    }
    match (named, numbers.as_slice()) {
        (None, [left, middle, right]) => {
            let preferred = match order {
                DateOrder::MonthDayYear => candidate(*right, *left, *middle),
                DateOrder::DayMonthYear => candidate(*right, *middle, *left),
                DateOrder::YearMonthDay => candidate(*left, *middle, *right),
            };
            preferred
                .or_else(|| candidate(*right, *left, *middle))
                .or_else(|| candidate(*left, *middle, *right))
                .or_else(|| candidate(*right, *middle, *left))
        }
        (None, [left, right]) => {
            let current = current_year()?;
            let preferred = if matches!(order, DateOrder::DayMonthYear) {
                candidate(current, *right, *left)
            } else {
                None
            };
            preferred
                .or_else(|| candidate(current, *left, *right))
                .or_else(|| candidate(current, *right, *left))
                .or_else(|| {
                    // A single dot may also be the group separator in a numeric serial.
                    if dots && text.contains('.') {
                        None
                    } else {
                        candidate(*right, *left, 1).or_else(|| candidate(*left, *right, 1))
                    }
                })
        }
        (Some(month), [day, year]) if ordinal_day => candidate(*year, month, *day),
        (Some(month), [left, right]) => {
            candidate(*right, month, *left).or_else(|| candidate(*left, month, *right))
        }
        (Some(month), [day]) if ordinal_day => candidate(current_year()?, month, *day),
        (Some(month), [number]) => {
            candidate(current_year()?, month, *number).or_else(|| candidate(*number, month, 1))
        }
        _ => None,
    }
}

fn parse_time(text: &str, japanese: bool, regional: Option<&Regional>) -> Option<NaiveTime> {
    parse_separated_time(text, japanese, regional)
        .or_else(|| regional?.parse_clock_picture(text))
}

fn parse_separated_time(text: &str, japanese: bool, regional: Option<&Regional>) -> Option<NaiveTime> {
    let text = text.trim().to_lowercase();
    let text = if japanese {
        let (text, meridiem) = [("午前", " am"), ("午後", " pm")]
            .into_iter()
            .find_map(|(name, abbreviation)| {
                text.strip_prefix(name)
                    .or_else(|| text.strip_suffix(name))
                    .map(|time| (time.trim(), abbreviation))
            })
            .unwrap_or((&text, ""));
        if let Some(hour) = text.strip_suffix('時') {
            format!("{hour}:00{meridiem}")
        } else {
            let text = text.strip_suffix(['分', '秒']).unwrap_or(text);
            text.replace(['時', '分'], ":") + meridiem
        }
    } else {
        text
    };
    let local_marker = regional.and_then(|regional| {
        [(false, "am"), (true, "pm")]
            .into_iter()
            .find_map(|(afternoon, standard)| {
                let marker = regional.clock_designator(afternoon).trim().to_lowercase();
                if marker.is_empty() {
                    return None;
                }
                text.strip_suffix(marker.as_str())
                    .or_else(|| text.strip_prefix(marker.as_str()))
                    .map(|digits| (digits, Some(standard)))
            })
    });
    let (digits, meridiem) = local_marker.unwrap_or_else(|| {
        ["am", "pm", "a", "p"]
            .into_iter()
            .find_map(|marker| {
                text.strip_suffix(marker)
                    .map(|digits| (digits, Some(marker)))
            })
            .unwrap_or((&text, None))
    });
    let (digits, local_separator) =
        normalize_separator(digits, regional.map(Regional::time_separator), ":");
    let parts = digits
        .split(|ch| matches!(ch, ':' | '.') || local_separator == Some(ch))
        .map(|part| part.trim().parse::<u32>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let [hour, rest @ ..] = parts.as_slice() else {
        return None;
    };
    if rest.len() > 2 || rest.is_empty() && meridiem.is_none() {
        return None;
    }
    let hour = match (*hour, meridiem) {
        (0..=11, Some("pm" | "p")) => hour + 12,
        (12, Some("am" | "a")) => 0,
        (hour, _) => hour,
    };
    NaiveTime::from_hms_opt(
        hour,
        rest.first().copied().unwrap_or(0),
        rest.get(1).copied().unwrap_or(0),
    )
}

pub(crate) fn parse(text: &str) -> Result<f64, Fault> {
    parse_with_order(text, DateOrder::MonthDayYear, None, system_date)
}

pub(crate) fn system_date() -> Option<NaiveDate> {
    Some(Local::now().date_naive())
}

#[cfg(test)]
pub(crate) fn parse_localized(text: &str, regional: &Regional) -> Result<f64, Fault> {
    parse_localized_with_date(text, regional, system_date)
}

pub(crate) fn parse_localized_with_date(
    text: &str,
    regional: &Regional,
    today: impl Fn() -> Option<NaiveDate>,
) -> Result<f64, Fault> {
    let text = regional.normalize_local_digits(text, regional.hijri.is_some());
    let order = if regional.is_chinese() && text.contains(['年', '月', '日']) {
        DateOrder::YearMonthDay
    } else {
        regional.effective_date_order()
    };
    parse_with_order(&text, order, Some(regional), today)
}

fn parse_with_order(
    text: &str,
    order: DateOrder,
    regional: Option<&Regional>,
    today: impl Fn() -> Option<NaiveDate>,
) -> Result<f64, Fault> {
    let japanese = matches!(order, DateOrder::YearMonthDay);
    let text = text.trim();
    let midnight = NaiveTime::MIN;
    if let Some(date) = parse_date(text, order, regional, &today)? {
        return date_serial(date, midnight);
    }
    if let Some(time) = parse_time(text, japanese, regional) {
        return date_serial(epoch(), time);
    }
    let korean = regional.is_some_and(Regional::uses_korean_date_syntax);
    for (index, delimiter) in text.char_indices() {
        let time_start = index + delimiter.len_utf8();
        let date_end = match delimiter {
            '日' if japanese => time_start,
            '일' if korean => time_start,
            'T' => index,
            whitespace if whitespace.is_whitespace() => index,
            _ => continue,
        };
        if let Some(time) = parse_time(&text[time_start..], japanese, regional)
            && let Some(date) = parse_date(text[..date_end].trim_end(), order, regional, &today)?
        {
            return date_serial(date, time);
        }
    }
    Err(MISMATCH)
}

pub(crate) fn chronological(serial: f64) -> f64 {
    serial.trunc() + serial.fract().abs()
}

fn calendar_date(year: i32, month: u32, day: u32, hijri: Option<i8>) -> Option<NaiveDate> {
    if let Some(adjustment) = hijri {
        crate::hijri::date(year, month, day, adjustment)
    } else {
        NaiveDate::from_ymd_opt(year, month, day)
    }
}

pub(crate) fn add(
    interval: &str,
    count: i32,
    serial: f64,
    hijri: Option<i8>,
) -> Result<f64, Fault> {
    validate(serial)?;
    let count = i64::from(count);
    let invalid = (5, "Invalid DateAdd interval or result");
    let (months, days) = match interval.to_ascii_lowercase().as_str() {
        "yyyy" => (count * 12, 0.),
        "q" => (count * 3, 0.),
        "m" => (count, 0.),
        "y" | "d" | "w" => (0, count as f64),
        "ww" => (0, count as f64 * 7.),
        "h" => (0, count as f64 / 24.),
        "n" => (0, count as f64 / 1_440.),
        "s" => (0, count as f64 / SECONDS_PER_DAY),
        _ => return Err(invalid),
    };
    if count == 0 {
        return Ok(serial);
    }
    let result = if months == 0 {
        chronological(serial) + days
    } else {
        let day = calendar_day(serial)?;
        let shifted = if let Some(adjustment) = hijri {
            let (year, month, day) = crate::hijri::parts(day, adjustment).ok_or(invalid)?;
            let month_index = i64::from(year) * 12 + i64::from(month - 1) + months;
            let year = i32::try_from(month_index.div_euclid(12)).map_err(|_| invalid)?;
            let month = month_index.rem_euclid(12) as u32 + 1;
            // VBA carries the thirtieth into the following month if the
            // destination Hijri month has only 29 days.
            crate::hijri::date(year, month, 1, adjustment)
                .and_then(|first| first.checked_add_days(chrono::Days::new(u64::from(day - 1))))
        } else {
            let offset = Months::new(u32::try_from(months.unsigned_abs()).map_err(|_| invalid)?);
            if months < 0 {
                day.checked_sub_months(offset)
            } else {
                day.checked_add_months(offset)
            }
        }
        .ok_or(invalid)?;
        shifted.signed_duration_since(epoch()).num_days() as f64 + serial.fract().abs()
    };
    let day = result.floor();
    validate(if day < 0. {
        day - (result - day)
    } else {
        result
    })
    .map_err(|_| invalid)
}

pub(crate) fn from_parts(
    year: i16,
    month: i16,
    day: i16,
    hijri: Option<i8>,
    window_end: i32,
) -> Result<f64, Fault> {
    let year = match year {
        0..=9999 => year_value(i32::from(year), window_end),
        _ => return Err((5, "Invalid DateSerial year")),
    };
    let month = i32::from(month) - 1;
    let start = calendar_date(
        year + month.div_euclid(12),
        month.rem_euclid(12) as u32 + 1,
        1,
        hijri,
    )
    .ok_or(OVERFLOW)?;
    let date = start
        .checked_add_signed(chrono::TimeDelta::days(i64::from(day) - 1))
        .ok_or(OVERFLOW)?;
    date_serial(date, NaiveTime::MIN)
}

#[derive(Clone, Copy)]
pub(crate) enum Component {
    Year,
    Month,
    Day,
    Hour,
    Minute,
    Second,
}

pub(crate) fn component(serial: f64, part: Component) -> Result<i16, Fault> {
    calendar_component(serial, part, None)
}

pub(crate) fn clock_date_text(serial: f64, hijri: Option<i8>) -> Result<String, Fault> {
    validate(serial)?;
    let date = calendar_day(serial)?;
    let (year, month, day) = if let Some(adjustment) = hijri {
        crate::hijri::parts(date, adjustment).ok_or(OVERFLOW)?
    } else {
        (date.year(), date.month(), date.day())
    };
    Ok(if cfg!(target_os = "macos") {
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        format!("{month:02}-{day:02}-{year:04}")
    })
}

pub(crate) fn calendar_component(
    serial: f64,
    part: Component,
    hijri: Option<i8>,
) -> Result<i16, Fault> {
    use Component::*;
    validate(serial)?;
    if let Some(adjustment) = hijri
        && matches!(part, Year | Month | Day)
    {
        let (year, month, day) =
            crate::hijri::parts(calendar_day(serial)?, adjustment).ok_or(OVERFLOW)?;
        return Ok(match part {
            Year => year as i16,
            Month => month as i16,
            Day => day as i16,
            _ => unreachable!(),
        });
    }
    let value = match part {
        Year => calendar_day(serial)?.year(),
        Month => calendar_day(serial)?.month() as i32,
        Day => calendar_day(serial)?.day() as i32,
        Hour => time_of_day(serial).hour() as i32,
        Minute => time_of_day(serial).minute() as i32,
        Second => time_of_day(serial).second() as i32,
    };
    Ok(value as i16)
}

fn week_start(date: NaiveDate, first_day: u32) -> NaiveDate {
    let offset = (date.weekday().num_days_from_sunday() + 7 - first_day) % 7;
    date - Days::new(u64::from(offset))
}

fn first_week(year: i32, first_day: u32, min_days: u32) -> NaiveDate {
    let anchor = NaiveDate::from_ymd_opt(year, 1, min_days).expect("January week anchor");
    week_start(anchor, first_day)
}

pub(crate) fn part(
    interval: &str,
    serial: f64,
    first_day: u32,
    min_days: u32,
) -> Result<i16, Fault> {
    calendar_part(interval, serial, first_day, min_days, None)
}

pub(crate) fn calendar_part(
    interval: &str,
    serial: f64,
    first_day: u32,
    min_days: u32,
    hijri: Option<i8>,
) -> Result<i16, Fault> {
    let day = calendar_day(serial)?;
    let interval = interval.to_ascii_lowercase();
    if let Some(adjustment) = hijri
        && matches!(interval.as_str(), "yyyy" | "q" | "m" | "y" | "d" | "ww")
    {
        let (year, month, date) = crate::hijri::parts(day, adjustment).ok_or(OVERFLOW)?;
        let new_year = |year| {
            crate::hijri::date(year, 1, min_days, adjustment)
                .map(|date| week_start(date, first_day))
                .ok_or(OVERFLOW)
        };
        let part = match interval.as_str() {
            "yyyy" => year as i16,
            "q" => ((month - 1) / 3 + 1) as i16,
            "m" => month as i16,
            "d" => date as i16,
            "y" => {
                (day.signed_duration_since(
                    crate::hijri::date(year, 1, 1, adjustment).ok_or(OVERFLOW)?,
                )
                .num_days()
                    + 1) as i16
            }
            "ww" => {
                let first_week = new_year(year)?;
                if day >= new_year(year + 1)? {
                    1
                } else {
                    let first_week = if day < first_week {
                        new_year(year - 1)?
                    } else {
                        first_week
                    };
                    (day.signed_duration_since(first_week).num_days() / 7 + 1) as i16
                }
            }
            _ => unreachable!(),
        };
        return Ok(part);
    }
    let value = match interval.as_str() {
        "yyyy" => day.year(),
        "q" => (day.month0() / 3 + 1) as i32,
        "m" => day.month() as i32,
        "y" => day.ordinal() as i32,
        "d" => day.day() as i32,
        "w" => (day.weekday().num_days_from_sunday() + 7 - first_day) as i32 % 7 + 1,
        "ww" => {
            let next = first_week(day.year() + 1, first_day, min_days);
            let start = first_week(day.year(), first_day, min_days);
            if day >= next {
                // Automation reports week 53 on a December Monday that starts the
                // following leap year's ISO week 1 (KB 200299).
                if first_day == 1
                    && min_days == 4
                    && day == next
                    && NaiveDate::from_ymd_opt(day.year() + 1, 2, 29).is_some()
                {
                    53
                } else {
                    1
                }
            } else {
                let start = if day < start {
                    first_week(day.year() - 1, first_day, min_days)
                } else {
                    start
                };
                (day.signed_duration_since(start).num_days() / 7 + 1) as i32
            }
        }
        "h" => return component(serial, Component::Hour),
        "n" => return component(serial, Component::Minute),
        "s" => return component(serial, Component::Second),
        _ => return Err((5, "Invalid DatePart interval")),
    };
    Ok(value as i16)
}

pub(crate) fn difference(
    interval: &str,
    start: f64,
    end: f64,
    first_day: u32,
    hijri: Option<i8>,
) -> Result<i32, Fault> {
    let first = calendar_day(start)?;
    let last = calendar_day(end)?;
    let days = last.signed_duration_since(first).num_days();
    let interval = interval.to_ascii_lowercase();
    if matches!(interval.as_str(), "yyyy" | "q" | "m") {
        let parts = |date: NaiveDate| {
            if let Some(adjustment) = hijri {
                crate::hijri::parts(date, adjustment)
                    .map(|(year, month, _)| (year, month as i32 - 1))
                    .ok_or(OVERFLOW)
            } else {
                Ok((date.year(), date.month0() as i32))
            }
        };
        let (first_year, first_month) = parts(first)?;
        let (last_year, last_month) = parts(last)?;
        let years = last_year - first_year;
        return Ok(match interval.as_str() {
            "yyyy" => years,
            "q" => years * 4 + last_month / 3 - first_month / 3,
            _ => years * 12 + last_month - first_month,
        });
    }
    let elapsed = match interval.as_str() {
        "y" | "d" => days,
        "w" => days / 7,
        "ww" => {
            week_start(last, first_day)
                .signed_duration_since(week_start(first, first_day))
                .num_days()
                / 7
        }
        "h" => {
            days * 24 + i64::from(time_of_day(end).hour()) - i64::from(time_of_day(start).hour())
        }
        "n" => {
            days * 1440 + i64::from(time_of_day(end).num_seconds_from_midnight() / 60)
                - i64::from(time_of_day(start).num_seconds_from_midnight() / 60)
        }
        "s" => {
            days * 86_400 + i64::from(time_of_day(end).num_seconds_from_midnight())
                - i64::from(time_of_day(start).num_seconds_from_midnight())
        }
        _ => return Err((5, "Invalid DateDiff interval")),
    };
    i32::try_from(elapsed).map_err(|_| OVERFLOW)
}

fn time_of_day(serial: f64) -> NaiveTime {
    let seconds = (serial.fract().abs() * SECONDS_PER_DAY).round() as u32;
    NaiveTime::from_num_seconds_from_midnight_opt(seconds.min(86_399), 0)
        .expect("valid time of day")
}

pub(crate) fn calendar_day(serial: f64) -> Result<NaiveDate, Fault> {
    let day = validate(serial)?.trunc() as i64;
    let days = Days::new(day.unsigned_abs());
    if day < 0 {
        epoch().checked_sub_days(days)
    } else {
        epoch().checked_add_days(days)
    }
    .ok_or(OVERFLOW)
}

pub(crate) fn format_datetime(
    serial: f64,
    style: i32,
    regional: &crate::regional::Regional,
) -> Result<String, Fault> {
    format_datetime_for_host(serial, style, regional, cfg!(windows))
}

pub(crate) fn format_datetime_for_host(
    serial: f64,
    style: i32,
    regional: &crate::regional::Regional,
    windows_formats: bool,
) -> Result<String, Fault> {
    let date = calendar_day(serial)?;
    let time = time_of_day(serial);
    Ok(match style {
        0 if date == epoch() => regional.format_time(time, true),
        0 if serial.fract() == 0.0 => regional.format_date(date, false)?,
        0 => format!(
            "{} {}",
            regional.format_date(date, false)?,
            regional.format_time(time, true)
        ),
        1 => regional.format_date_for_host(date, true, windows_formats)?,
        2 => regional.format_date(date, false)?,
        3 => regional.format_time(time, true),
        4 => regional.format_time(time, false),
        _ => return Err((5, "Invalid FormatDateTime style")),
    })
}

pub(crate) fn format_medium_date(
    serial: f64,
    regional: &Regional,
    windows_formats: bool,
) -> Result<String, Fault> {
    validate(serial)?;
    #[cfg(windows)]
    if windows_formats && let Some(text) = regional.system_medium_date(serial) {
        return Ok(text);
    }
    let date = calendar_day(serial)?;
    let (year, month, day) = if let Some(adjustment) = regional.hijri {
        crate::hijri::parts(date, adjustment).ok_or(OVERFLOW)?
    } else {
        (date.year(), date.month(), date.day())
    };
    Ok(regional.format_medium_date_parts(year, month, day, windows_formats))
}

pub(crate) fn format_medium_time(serial: f64, regional: &Regional) -> String {
    regional.format_medium_time(time_of_day(serial))
}

fn format_japanese_era(date: NaiveDate, pattern: &str, windows_formats: bool) -> Result<String, Fault> {
    // The Japanese era calendar in Windows begins at Meiji 1 on 1868-01-01.
    let eras = [
        ((2019, 5, 1), "R", "令", "令和"),
        ((1989, 1, 8), "H", "平", "平成"),
        ((1926, 12, 25), "S", "昭", "昭和"),
        ((1912, 7, 30), "T", "大", "大正"),
        ((1868, 1, 1), "M", "明", "明治"),
    ];
    let (start, initial, abbreviated, name) = eras
        .into_iter()
        .find(|(start, ..)| *start <= (date.year(), date.month(), date.day()))
        .ok_or((5, "Date precedes the Japanese era calendar"))?;
    let year = date.year() - start.0 + 1;
    Ok(match pattern {
        "g" => initial.into(),
        "gg" if !windows_formats => match initial {
            "M" => "㍾",
            "T" => "㍽",
            "S" => "㍼",
            "H" => "㍻",
            "R" => "㋿",
            _ => unreachable!("known Japanese era"),
        }.into(),
        "gg" => abbreviated.into(),
        "ggg" => name.into(),
        "e" => year.to_string(),
        "ee" => format!("{year:02}"),
        _ => unreachable!("validated Japanese era picture"),
    })
}

pub(crate) struct DatePicture(Vec<DatePictureItem>);

enum DatePictureItem {
    Literal(Vec<u16>),
    DateSeparator,
    TimeSeparator,
    Token {
        pattern: &'static str,
        original: Vec<u16>,
    },
}

impl DatePicture {
    #[cfg(test)]
    pub(crate) fn parse(picture: &str) -> Option<Self> {
        Self::parse_units(&picture.encode_utf16().collect::<Vec<_>>())
    }

    pub(crate) fn parse_units(mut picture: &[u16]) -> Option<Self> {
        const TOKENS: &[&str] = &[
            "dddddd", "ddddd", "ttttt", "am/pm", "ampm", "yyyy", "mmmm", "dddd", "aaaa", "oooo",
            "mmm", "ddd", "aaa", "ggg", "a/p", "yy", "ww", "dd", "mm", "hh", "nn", "ss", "gg",
            "ee", "c", "d", "w", "m", "q", "y", "h", "n", "s", "g", "e",
        ];
        let mut items = Vec::new();
        while let Some(&unit) = picture.first() {
            let (item, consumed) = match u8::try_from(unit).ok() {
                Some(b'"') => {
                    let end = 1 + picture[1..].iter().position(|&next| next == unit)?;
                    (DatePictureItem::Literal(picture[1..end].to_vec()), end + 1)
                }
                Some(b'\\') => {
                    let len = 1 + crate::format_picture::escaped_literal_length(&picture[1..])?;
                    (DatePictureItem::Literal(picture[1..len].to_vec()), len)
                }
                Some(b'/') => (DatePictureItem::DateSeparator, 1),
                Some(b':') => (DatePictureItem::TimeSeparator, 1),
                Some(ch) if ch.is_ascii_alphabetic() => {
                    let (&pattern, original) = TOKENS.iter().find_map(|token| {
                        let original = picture.get(..token.len())?;
                        original
                            .iter()
                            .zip(token.bytes())
                            .all(|(&unit, expected)| {
                                u8::try_from(unit)
                                    .is_ok_and(|ascii| ascii.eq_ignore_ascii_case(&expected))
                            })
                            .then_some((token, original))
                    })?;
                    (
                        DatePictureItem::Token {
                            pattern,
                            original: original.to_vec(),
                        },
                        pattern.len(),
                    )
                }
                Some(ch) if ch.is_ascii_digit() || b"#@&!%;<>".contains(&ch) => return None,
                _ => (DatePictureItem::Literal(vec![unit]), 1),
            };
            items.push(item);
            picture = &picture[consumed..];
        }
        items
            .iter()
            .any(|item| matches!(item, DatePictureItem::Token { .. }))
            .then_some(Self(items))
    }

    #[cfg(test)]
    pub(crate) fn format(
        &self,
        serial: f64,
        regional: &Regional,
        first_day: u32,
        min_days: u32,
    ) -> Result<String, Fault> {
        let Value::Text(text) = self.format_units(serial, regional, first_day, min_days, cfg!(windows))? else {
            return Err(MISMATCH);
        };
        Ok(text)
    }

    pub(crate) fn format_units(
        &self,
        serial: f64,
        regional: &Regional,
        first_day: u32,
        min_days: u32,
        windows_formats: bool,
    ) -> Result<Value, Fault> {
        let date = calendar_day(serial)?;
        let (year, month, day) = if let Some(adjustment) = regional.hijri {
            crate::hijri::parts(date, adjustment).ok_or(OVERFLOW)?
        } else {
            (date.year(), date.month(), date.day())
        };
        let time = time_of_day(serial);
        let mut seen_designator = false;
        // Both Japanese Excel editions use English Gregorian names for
        // ddd/mmm. The localized aliases aaa/oooo retain the system names.
        let japanese_picture = regional.uses_japanese_era_pictures();
        let numeric_day = self.0.iter().any(|item| {
            matches!(item, DatePictureItem::Token { pattern: "d" | "dd", .. })
        });
        let mut after_hour = false;
        let mut text = Vec::new();
        for (position, item) in self.0.iter().enumerate() {
            let (pattern, original) = match item {
                DatePictureItem::Literal(literal) => {
                    text.extend_from_slice(literal);
                    // Only a field consumes the preceding hour. Literal
                    // punctuation and quoted text can separate h from mm.
                    continue;
                }
                DatePictureItem::DateSeparator => {
                    text.extend(regional.date_separator().encode_utf16());
                    continue;
                }
                DatePictureItem::TimeSeparator => {
                    text.extend(regional.time_separator().encode_utf16());
                    continue;
                }
                DatePictureItem::Token { pattern, original } => (*pattern, original),
            };
            let rendered = match pattern {
                "c" => format_datetime(serial, 0, regional)?,
                "d" => day.to_string(),
                "dd" => format!("{day:02}"),
                "ddd" | "dddd" if japanese_picture => {
                    date.format(if pattern == "ddd" { "%a" } else { "%A" })
                        .to_string()
                }
                "ddd" | "dddd" => regional.picture_weekday(date, pattern == "ddd"),
                "aaa" | "aaaa" => {
                    regional.weekday_name(date.weekday().num_days_from_sunday(), pattern == "aaa")
                }
                "ddddd" | "dddddd" => regional.format_date_for_host(date, pattern == "dddddd", windows_formats)?,
                "w" | "ww" | "q" | "y" => {
                    calendar_part(pattern, serial, first_day, min_days, regional.hijri)?.to_string()
                }
                "yyyy" => format!("{year:04}"),
                "yy" => format!("{:02}", year % 100),
                "m" if after_hour => time.minute().to_string(),
                "mm" if after_hour => format!("{:02}", time.minute()),
                "m" => month.to_string(),
                "mm" => format!("{month:02}"),
                "mmm" | "mmmm" if japanese_picture => {
                    date.format(if pattern == "mmm" { "%b" } else { "%B" })
                        .to_string()
                }
                "mmm" | "mmmm" => regional.picture_month(month, pattern == "mmm", numeric_day),
                "oooo" => regional.month_name(month, false),
                "g" | "gg" | "ggg" | "e" | "ee" if regional.uses_japanese_era_pictures() => {
                    format_japanese_era(date, pattern, windows_formats)?
                }
                "g" | "gg" | "ggg" | "e" | "ee" => {
                    return Err((5, "Japanese era picture requires the Japanese Gregorian locale"));
                }
                "h" | "hh" => {
                    // A designator changes the nearest preceding hour field and
                    // puts future fields in 12-hour mode. Each following run
                    // ends at the next hour, so the lookahead is linear overall.
                    let following = self.0[position + 1..].iter()
                        .take_while(|item| !matches!(item, DatePictureItem::Token { pattern: "h" | "hh", .. }))
                        .filter(|item| matches!(item, DatePictureItem::Token { pattern: "am/pm" | "a/p" | "ampm", .. }))
                        .count();
                    let short = pattern == "h";
                    match following + usize::from(seen_designator) {
                        0 | 2 if short => time.hour().to_string(),
                        0 | 2 => format!("{:02}", time.hour()),
                        1 if short => time.hour12().1.to_string(),
                        1 => format!("{:02}", time.hour12().1),
                        // Repeated designators advance into the localized
                        // weekday, month and era fields in Japanese Excel.
                        3 if japanese_picture => regional.weekday_name(date.weekday().num_days_from_sunday(), short),
                        4 if japanese_picture && short && windows_formats => month.to_string(),
                        4 if japanese_picture => regional.month_name(month, short),
                        5 if japanese_picture && short => format_japanese_era(date, "g", windows_formats)?,
                        _ => return Err((5, "Unsupported repeated clock designators")),
                    }
                }
                "n" => time.minute().to_string(),
                "nn" => format!("{:02}", time.minute()),
                "s" => time.second().to_string(),
                "ss" => format!("{:02}", time.second()),
                "ttttt" => regional.format_time(time, true),
                "am/pm" | "a/p" => {
                    seen_designator = true;
                    let long = pattern == "am/pm";
                    let label = match (long, time.hour() < 12) {
                        (true, true) => "AM",
                        (true, false) => "PM",
                        (false, true) => "A",
                        (false, false) => "P",
                    };
                    let lower = original[0] == u16::from(b'a');
                    text.extend(label.bytes().map(|byte| {
                        u16::from(if lower { byte.to_ascii_lowercase() } else { byte })
                    }));
                    after_hour = false;
                    continue;
                }
                "ampm" => {
                    seen_designator = true;
                    regional.clock_designator(time.hour() >= 12).into()
                }
                _ => unreachable!("validated VBA date picture"),
            };
            text.extend(rendered.encode_utf16());
            after_hour = matches!(pattern, "h" | "hh");
        }
        Ok(Value::from_utf16(text))
    }
}

pub(crate) fn text(serial: f64) -> String {
    let Ok(date) = calendar_day(serial) else {
        return "Invalid date".into();
    };
    let time = time_of_day(serial);
    if time == NaiveTime::MIN {
        date.to_string()
    } else {
        if serial.trunc() == 0. {
            time.to_string()
        } else {
            format!("{date} {time}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_fields_follow_the_nearest_hour_and_first_designator_letter() {
        let settings = Regional::from_locale(Some(&"ja-JP".parse().unwrap()));
        for (mask, hour, expected) in [
            ("h-mm", 0., "0-05"),
            ("h/mm", 12., "12/05"),
            ("h:mm aM/Pm", 0., "12:05 am"),
            ("h:mm Am/pM", 12., "12:05 PM"),
            ("h h A/P", 16., "16 4 P"),
            ("h A/P h A/P", 16., "4 P 16 P"),
            ("h:mm:ss mm", 16., "16:05:00 01"),
            ("ddd dddd mmm mmmm", 16., "Tue Tuesday Jan January"),
        ] {
            let serial = 45300.0 + (hour * 60.0 + 5.0) / 1440.0;
            let picture = DatePicture::parse(mask).unwrap();
            for windows in [true, false] {
                assert_eq!(picture.format_units(serial, &settings, 0, 1, windows).unwrap(),
                    Value::Text(expected.into()), "{mask}");
            }
        }
    }

    #[test]
    fn general_date_pictures_keep_fractional_times_that_display_as_midnight() {
        struct English;
        impl crate::Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let result = crate::parse_module(
            r#"
Sub Main()
    Dim part As Double
    part = 0.25 / 86400#
    Debug.Print Format$(CDate(2 + part), "General Date")
    Debug.Print Format$(CDate(2 + part), "c")
    Debug.Print FormatDateTime(CDate(-1 - part), vbGeneralDate)
    Debug.Print Format$(CDate(2), "c")
    Debug.Print Format$(CDate(0), "General Date")
    Debug.Print Format$(CDate(-0.25), "c")
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut English)
        .unwrap();
        assert_eq!(
            result.immediate_output,
            [
                "1/1/1900 12:00:00 AM",
                "1/1/1900 12:00:00 AM",
                "12/29/1899 12:00:00 AM",
                "1/1/1900",
                "12:00:00 AM",
                "6:00:00 AM",
            ]
        );
    }

    #[test]
    fn japanese_custom_dates_follow_the_host_profile_on_either_target() {
        struct Japanese(bool);
        impl crate::Host for Japanese {
            fn comparison_locale(&self) -> Option<&str> {
                Some("ja-JP")
            }

            fn windows_format_conventions(&self) -> bool {
                self.0
            }
        }
        let source = r#"
Sub Main()
    Debug.Print Format$(#2/29/2024#, "dddd mmmm"), Format(#2/29/2024#, "aaa")
End Sub
"#;
        for (windows, expected) in [
            (true, "Thursday February\t木"),
            (false, "Thursday February\t木"),
        ] {
            let output = crate::parse_module(source)
                .unwrap()
                .load()
                .unwrap()
                .invoke_with_host("Main", &[], &mut Japanese(windows))
                .unwrap();
            assert_eq!(output.immediate_output, [expected]);
        }
    }

    #[test]
    #[cfg(not(windows))]
    fn korean_regional_formatting_and_date_parsing_use_local_conventions() {
        let regional = Regional::from_locale(Some(&"ko-KR".parse().unwrap()));
        let serial = parse("9/18/2024 14:05:06").unwrap();
        for local in [
            "24. 9. 18. 오후 2:05:06",
            "2024년 9월 18일 오후 2:05:06",
            "2024년9월18일 오후 2:05:06",
        ] {
            assert_eq!(parse_localized(local, &regional).unwrap(), serial, "{local}");
        }
        assert!(parse_localized("2024. 9.. 18.", &regional).is_err());
        let date = calendar_day(serial).unwrap();
        assert_eq!(regional.format_date(date, false).unwrap(), "24. 9. 18.");
        assert_eq!(regional.format_date(date, true).unwrap(), "2024년 9월 18일");
        assert_eq!(format_medium_date(serial, &regional, false).unwrap(), "2024. 9. 18.");
        assert_eq!(format_medium_time(serial, &regional), "오후 2:05");
        assert_eq!(
            DatePicture::parse("mmmm dddd ampm h:nn:ss").unwrap().format(serial, &regional, 0, 1).unwrap(),
            "9월 수요일 오후 2:05:06",
        );
        assert_eq!(regional.currency_digits(), 0);
        assert_eq!(regional.format_worksheet_currency("1234"), "₩1,234");
    }

    #[test]
    fn separates_east_asian_dates_and_times_after_the_day_suffix() {
        let date_time = super::parse("2/29/2024 5:20:06 PM").unwrap();
        for (locale, text) in [
            ("ja-JP", "2024年2月29日午後5時20分06秒"),
            ("ko-KR", "2024년2월29일오후 5:20:06"),
        ] {
            let regional = Regional::from_locale(Some(&locale.parse().unwrap()));
            assert_eq!(parse_localized(text, &regional), Ok(date_time), "{locale}");
        }
    }

    #[test]
    fn localized_dates_without_a_year_use_the_local_calendar_date() {
        let today = || NaiveDate::from_ymd_opt(2024, 1, 1);
        let regional = Regional::from_locale(Some(&"de-DE".parse().unwrap()));
        let parse = |text| parse_date(text, regional.date_order, Some(&regional), today).unwrap();
        assert_eq!(parse("29.02"), NaiveDate::from_ymd_opt(2024, 2, 29));
        assert_eq!(parse("31 . 01"), NaiveDate::from_ymd_opt(2024, 1, 31));
        assert_eq!(parse("01.12.2030"), NaiveDate::from_ymd_opt(2030, 12, 1));
        for text in ["29. Februar 2024", "29. Feb. 2024", "29. Februar"] {
            assert_eq!(parse(text), NaiveDate::from_ymd_opt(2024, 2, 29), "{text}");
        }
        assert_eq!(
            parse_localized("29. Februar 2024 18:05", &regional).unwrap(),
            super::parse("2/29/2024 18:05").unwrap()
        );
        for text in [
            "1.002",
            "1.234",
            "31..01",
            "1.234.567",
            "29.. Februar 2024",
            "29. Februar 2100",
            "31. Februar",
            "Donnerstag, 29. Februar 2024",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }

        let mut regional = Regional::from_locale(Some(&"ar-SA".parse().unwrap()));
        regional.hijri = Some(0);
        let year = crate::hijri::parts(today().unwrap(), 0).unwrap().0;
        assert_eq!(
            parse_date("1 Ramadan", regional.date_order, Some(&regional), today).unwrap(),
            crate::hijri::date(year, 9, 1, 0),
        );
    }
}
