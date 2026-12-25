// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The tabular Hijri calendar with a regional day adjustment.

use chrono::{NaiveDate, TimeDelta};

pub(crate) const MONTHS: [&str; 12] = [
    "Muharram",
    "Safar",
    "Rabi I",
    "Rabi II",
    "Jumada I",
    "Jumada II",
    "Rajab",
    "Shaban",
    "Ramadan",
    "Shawwal",
    "Dhu al-Qadah",
    "Dhu al-Hijjah",
];

pub(crate) const EXCEL_ARABIC_MONTHS: [&str; 12] = [
    "محرم", "صفر", "ربيع الاول", "ربيع الثاني", "جمادى الاولى", "جمادى الثانية",
    "رجب", "شعبان", "رمضان", "شوال", "ذو القعدة", "ذو الحجة",
];

pub(crate) const ARABIC_MONTHS: [&str; 12] = [
    "محرم",
    "صفر",
    "ربيع الأول",
    "ربيع الآخر",
    "جمادى الأولى",
    "جمادى الآخرة",
    "رجب",
    "شعبان",
    "رمضان",
    "شوال",
    "ذو القعدة",
    "ذو الحجة",
];

pub(crate) fn named_month(name: &str) -> Option<i32> {
    fn words(name: &str) -> impl Iterator<Item = &str> {
        name.split(|ch: char| ch.is_whitespace() || ch == '-')
            .filter(|part| !part.is_empty())
    }
    MONTHS
        .iter()
        .zip(ARABIC_MONTHS)
        .zip(EXCEL_ARABIC_MONTHS)
        .position(|((latin, arabic), excel)| {
            [*latin, arabic, excel].iter().any(|candidate| {
                words(candidate)
                    .map(str::to_lowercase)
                    .eq(words(name).map(str::to_lowercase))
            })
        })
        .map(|month| month as i32 + 1)
}

fn epoch() -> NaiveDate {
    NaiveDate::from_ymd_opt(622, 7, 18).expect("valid Hijri epoch")
}

fn start_of_year(year: i64) -> i64 {
    (year - 1) * 354 + (3 + year * 11) / 30
}

fn start_of_month(month: u32) -> i64 {
    (i64::from(month - 1) * 59 + 1) / 2
}

pub(crate) fn month_days(year: i32, month: u32) -> u32 {
    if month == 12 {
        (start_of_year(i64::from(year) + 1) - start_of_year(i64::from(year)) - start_of_month(12))
            as u32
    } else {
        (start_of_month(month + 1) - start_of_month(month)) as u32
    }
}

pub(crate) fn date(year: i32, month: u32, day: u32, adjustment: i8) -> Option<NaiveDate> {
    if year < 100 || !(1..=12).contains(&month) || !(1..=month_days(year, month)).contains(&day) {
        return None;
    }
    let offset = start_of_year(i64::from(year)) + start_of_month(month) + i64::from(day - 1);
    epoch().checked_add_signed(TimeDelta::days(offset - i64::from(adjustment)))
}

pub(crate) fn parts(date: NaiveDate, adjustment: i8) -> Option<(i32, u32, u32)> {
    let index = date.signed_duration_since(epoch()).num_days() + i64::from(adjustment);
    if index < start_of_year(100) {
        return None;
    }
    let mut year = index * 30 / 10_631 + 1;
    if index < start_of_year(year) {
        year -= 1;
    } else if index >= start_of_year(year + 1) {
        year += 1;
    }
    let in_year = index - start_of_year(year);
    let month = (1..=12)
        .rev()
        .find(|&month| start_of_month(month) <= in_year)?;
    let day = (in_year - start_of_month(month) + 1) as u32;
    Some((year as i32, month, day))
}
