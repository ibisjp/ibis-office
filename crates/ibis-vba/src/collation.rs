// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::cmp::Ordering;

use icu_collator::{
    Collator, CollatorBorrowed, CollatorPreferences,
    options::{CollatorOptions, Strength},
};
use icu_locale_core::Locale;

pub(crate) type TextCollator = CollatorBorrowed<'static>;

pub(crate) fn system_locale(override_locale: Option<&str>) -> Option<Locale> {
    let system = override_locale
        .is_none()
        .then(sys_locale::get_locale)
        .flatten();
    override_locale
        .or(system.as_deref())
        .and_then(|tag| tag.parse::<Locale>().ok())
}

pub(crate) fn system_collator(locale: Option<Locale>) -> TextCollator {
    let locale = locale.map(CollatorPreferences::from).unwrap_or_default();
    let mut options = CollatorOptions::default();
    options.strength = Some(Strength::Secondary);
    Collator::try_new(locale, options)
        .or_else(|_| Collator::try_new(Default::default(), options))
        .expect("compiled ICU data includes the root collation")
}

pub(crate) fn lcid_collator(lcid: u32) -> Option<TextCollator> {
    let locale = locale_for_lcid(lcid)?;
    Some(system_collator(Some(locale)))
}

#[cfg(windows)]
pub(crate) fn locale_for_lcid(lcid: u32) -> Option<Locale> {
    use windows::Win32::Globalization::{LCIDToLocaleName, LOCALE_ALLOW_NEUTRAL_NAMES};

    let mut buffer = [0u16; 85];
    // SAFETY: the API receives a writable buffer and its length from the slice.
    let length = unsafe { LCIDToLocaleName(lcid, Some(&mut buffer), LOCALE_ALLOW_NEUTRAL_NAMES) };
    if length <= 0 {
        return None;
    }
    let name = String::from_utf16(buffer.get(..usize::try_from(length - 1).ok()?)?).ok()?;
    let tag = match name.as_str() {
        "" => "und",
        "de-DE_phoneb" => "de-DE-u-co-phonebk",
        "es-ES_tradnl" => "es-ES-u-co-trad",
        "zh-CN_stroke" => "zh-CN-u-co-stroke",
        "zh-TW_pronun" => "zh-TW-u-co-zhuyin",
        "zh-TW_radstr" => "zh-TW-u-co-unihan",
        _ => &name,
    };
    tag.parse().ok()
}

#[cfg(not(windows))]
pub(crate) fn locale_for_lcid(lcid: u32) -> Option<Locale> {
    let tag = match lcid {
        0x007F => "und",
        0x0401 => "ar-SA",
        0x0404 => "zh-TW",
        0x0407 => "de-DE",
        0x0409 => "en-US",
        0x040A => "es-ES-u-co-trad",
        0x040C => "fr-FR",
        0x0410 => "it-IT",
        0x0411 => "ja-JP",
        0x0412 => "ko-KR",
        0x0413 => "nl-NL",
        0x0416 => "pt-BR",
        0x0419 => "ru-RU",
        0x041D => "sv-SE",
        0x041F => "tr-TR",
        0x0439 => "hi-IN",
        0x0804 => "zh-CN",
        0x0809 => "en-GB",
        0x0C0A => "es-ES",
        0x10407 => "de-DE-u-co-phonebk",
        _ => return None,
    };
    tag.parse().ok()
}

pub(crate) fn compare(left: &str, right: &str, text: Option<&TextCollator>) -> Ordering {
    match text {
        Some(collator) => collator.compare(left, right),
        None => left.encode_utf16().cmp(right.encode_utf16()),
    }
}

pub(crate) fn compare_utf16(left: &[u16], right: &[u16], text: Option<&TextCollator>) -> Ordering {
    fn isolated_units(units: &[u16]) -> impl Iterator<Item = u16> + '_ {
        char::decode_utf16(units.iter().copied())
            .filter_map(|decoded| decoded.err().map(|error| error.unpaired_surrogate()))
    }

    match text {
        Some(collator) => collator
            .compare_utf16(left, right)
            // Preserve distinct VBA values when ICU treats malformed units as replacements.
            .then_with(|| isolated_units(left).cmp(isolated_units(right))),
        None => left.cmp(right),
    }
}

pub(crate) fn compare_chars(left: char, right: char, text: Option<&TextCollator>) -> Ordering {
    match text {
        Some(collator) => collator.compare(
            left.encode_utf8(&mut [0; 4]),
            right.encode_utf8(&mut [0; 4]),
        ),
        None => left.cmp(&right),
    }
}
