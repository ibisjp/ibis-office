// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use icu_locale_core::Locale;
use icu_normalizer::properties::CanonicalCombiningClassMapBorrowed;

use crate::{
    Value,
    value::{Fault, MAX_TEXT_BYTES},
};

pub(crate) const INVALID_CONVERSION: Fault = (5, "Invalid StrConv conversion");

pub(crate) fn convert_text(
    value: &Value,
    conversion: u8,
    locale: Option<&Locale>,
) -> Result<Value, Fault> {
    let language = locale.map(|locale| locale.id.language.as_str());
    let width = conversion & 12;
    let kana = conversion & 48;
    if width == 12
        || kana == 48
        || width != 0 && !matches!(language, Some("ja" | "ko" | "zh"))
        || kana != 0 && language != Some("ja")
    {
        return Err(INVALID_CONVERSION);
    }
    if conversion == 0 {
        return Ok(value.clone());
    }
    let case = conversion & 3;
    let turkic = !cfg!(target_os = "macos") && matches!(language, Some("tr" | "az"));
    let mut start_word = true;
    let mut transform = |text: &str| -> Result<String, Fault> {
        let cased = map_case(text, case, turkic, &mut start_word);
        if width == 0 && kana == 0 {
            Ok(cased)
        } else {
            map_width_and_kana(&cased, width, kana, locale)
        }
    };
    let converted = if let Value::Text(text) = value {
        Value::Text(transform(text)?)
    } else {
        // Case mapping must leave each unpaired UTF-16 code unit intact.
        let mut converted = Vec::new();
        let mut segment = String::new();
        for ch in char::decode_utf16(value.utf16().iter().copied()) {
            match ch {
                Ok(ch) => segment.push(ch),
                Err(err) => {
                    converted.extend(transform(&segment)?.encode_utf16());
                    segment.clear();
                    converted.push(err.unpaired_surrogate());
                }
            }
        }
        converted.extend(transform(&segment)?.encode_utf16());
        Value::from_utf16(converted)
    };
    let converted = if width == 0
        && kana == 0
        && let Value::ByteString(original) = value
        && let [last] = original.as_chunks::<2>().1
    {
        // Case mapping sees only complete code units. Keep the final raw byte.
        let mut bytes = converted.string_bytes().into_owned();
        bytes.push(*last);
        Value::from_string_bytes(bytes)
    } else {
        converted
    };
    let bytes = match &converted {
        Value::Text(text) => text.len(),
        value => value.string_byte_len(),
    };
    if bytes > MAX_TEXT_BYTES {
        return Err((14, "VBA string exceeds the execution limit"));
    }
    Ok(converted)
}

pub(crate) fn to_ansi(
    value: &Value,
    encoding: &'static encoding_rs::Encoding,
) -> Result<Value, Fault> {
    use encoding_rs::EncoderResult;

    let text = value.text();
    let mut remaining = text.as_str();
    let mut encoder = encoding.new_encoder();
    let mut bytes = Vec::with_capacity(text.len());
    let mut block = [0; 256];
    loop {
        let (result, read, written) =
            encoder.encode_from_utf8_without_replacement(remaining, &mut block, true);
        bytes.extend_from_slice(&block[..written]);
        remaining = &remaining[read..];
        if matches!(result, EncoderResult::Unmappable(_)) {
            bytes.push(b'?');
        }
        if bytes.len() > MAX_TEXT_BYTES {
            return Err((14, "VBA string exceeds the execution limit"));
        }
        if result == EncoderResult::InputEmpty {
            return Ok(Value::from_string_bytes(bytes));
        }
    }
}

fn map_case(text: &str, case: u8, turkic: bool, start_word: &mut bool) -> String {
    // limit-ok: input text bounded by VBA string MAX_TEXT_BYTES
    match case {
        0 => return text.to_owned(),
        1 if !turkic => return text.to_uppercase(),
        2 if !turkic => return text.to_lowercase(),
        _ => {}
    }
    let mut output = String::with_capacity(text.len());
    let mut removed_dot = None;
    for (index, ch) in text.char_indices() {
        if removed_dot == Some(index) {
            continue;
        }
        if case == 3
            && matches!(
                ch,
                '\0' | '\t' | '\n' | '\u{000b}' | '\u{000c}' | '\r' | ' ' | '\u{3000}'
            )
        {
            output.push(ch);
            *start_word = true;
        } else {
            if case == 1 || case == 3 && *start_word {
                if turkic && ch == 'i' {
                    output.push('İ');
                } else {
                    output.extend(ch.to_uppercase());
                }
            } else {
                match (turkic, ch) {
                    (true, 'I') => {
                        // Unicode Before_Dot stops at the next starter or above-mark.
                        let classes = CanonicalCombiningClassMapBorrowed::new();
                        let following = index + ch.len_utf8();
                        removed_dot = text[following..]
                            .char_indices()
                            .find(|&(_, next)| matches!(classes.get_u8(next), 0 | 230))
                            .filter(|&(_, next)| next == '\u{307}')
                            .map(|(offset, _)| following + offset);
                        output.push(if removed_dot.is_some() { 'i' } else { 'ı' });
                    }
                    (true, 'İ') => output.push('i'),
                    _ => output.extend(ch.to_lowercase()),
                }
            }
            *start_word = false;
        }
    }
    output
}

#[cfg(windows)]
fn map_width_and_kana(
    text: &str,
    width: u8,
    kana: u8,
    locale: Option<&Locale>,
) -> Result<String, Fault> {
    // limit-ok: input text bounded by VBA string MAX_TEXT_BYTES
    use windows::{
        Win32::{
            Foundation::LPARAM,
            Globalization::{
                LCMAP_FULLWIDTH, LCMAP_HALFWIDTH, LCMAP_HIRAGANA, LCMAP_KATAKANA, LCMapStringEx,
            },
        },
        core::PCWSTR,
    };

    if text.is_empty() {
        return Ok(String::new());
    }
    let flags = match width {
        4 => LCMAP_FULLWIDTH,
        8 => LCMAP_HALFWIDTH,
        _ => 0,
    } | match kana {
        16 => LCMAP_KATAKANA,
        32 => LCMAP_HIRAGANA,
        _ => 0,
    };
    let name: Vec<_> = locale
        .ok_or(INVALID_CONVERSION)?
        .id
        .to_string()
        .encode_utf16()
        .chain([0])
        .collect();
    let name = PCWSTR(name.as_ptr());
    let units: Vec<_> = text.encode_utf16().collect();
    // The locale name is NUL-terminated, and the API borrows the source and destination spans.
    let len = unsafe { LCMapStringEx(name, flags, &units, None, None, None, LPARAM(0)) };
    if len <= 0 {
        return Err(INVALID_CONVERSION);
    }
    if len as usize > MAX_TEXT_BYTES {
        return Err((14, "VBA string exceeds the execution limit"));
    }
    let mut output = vec![0; len as usize];
    let len = unsafe {
        LCMapStringEx(
            name,
            flags,
            &units,
            Some(&mut output),
            None,
            None,
            LPARAM(0),
        )
    };
    if len <= 0 {
        return Err(INVALID_CONVERSION);
    }
    String::from_utf16(&output[..len as usize]).map_err(|_| INVALID_CONVERSION)
}

#[cfg(not(windows))]
fn map_width_and_kana(
    text: &str,
    width: u8,
    kana: u8,
    _: Option<&Locale>,
) -> Result<String, Fault> {
    // limit-ok: input text bounded by VBA string MAX_TEXT_BYTES
    const KATAKANA: &str = "。「」、・ヲァィゥェォャュョッーアイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン";
    let mut output = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(mut ch) = chars.next() {
        if width == 4 || kana == 32 {
            if let Some(index) = (ch as u32).checked_sub(0xff61).filter(|&index| index <= 60) {
                ch = KATAKANA
                    .chars()
                    .nth(index as usize)
                    .expect("half-width katakana index");
                if let Some(voiced) = chars.peek().and_then(|&mark| voiced_kana(ch, mark)) {
                    chars.next();
                    ch = voiced;
                }
            } else if width == 4 {
                ch = match ch {
                    ' ' => '　',
                    '!'..='~' => char::from_u32(ch as u32 + 0xfee0).unwrap(),
                    'ﾞ' => '゛',
                    'ﾟ' => '゜',
                    _ => ch,
                };
            }
        }
        ch = match (kana, ch) {
            (16, 'ぁ'..='ゖ' | 'ゝ'..='ゞ') => char::from_u32(ch as u32 + 0x60).unwrap(),
            (32, 'ァ'..='ヶ' | 'ヽ'..='ヾ') => char::from_u32(ch as u32 - 0x60).unwrap(),
            _ => ch,
        };
        if width == 8 {
            ch = match ch {
                '　' => ' ',
                '！'..='～' => char::from_u32(ch as u32 - 0xfee0).unwrap(),
                '゛' | '\u{3099}' => 'ﾞ',
                '゜' | '\u{309a}' => 'ﾟ',
                _ => ch,
            };
            if let Some((index, mark)) = KATAKANA.chars().enumerate().find_map(|(index, base)| {
                if ch == base {
                    Some((index, None))
                } else {
                    ['ﾞ', 'ﾟ']
                        .into_iter()
                        .find(|&mark| voiced_kana(base, mark) == Some(ch))
                        .map(|mark| (index, Some(mark)))
                }
            }) {
                output.push(char::from_u32(0xff61 + index as u32).unwrap());
                output.extend(mark);
                continue;
            }
        }
        output.push(ch);
    }
    Ok(output)
}

#[cfg(not(windows))]
fn voiced_kana(ch: char, mark: char) -> Option<char> {
    match (ch, mark) {
        ('ウ', 'ﾞ') => Some('ヴ'),
        ('ワ', 'ﾞ') => Some('ヷ'),
        ('ヲ', 'ﾞ') => Some('ヺ'),
        (_, 'ﾞ') if "カキクケコサシスセソタチツテトハヒフヘホ".contains(ch) => {
            char::from_u32(ch as u32 + 1)
        }
        (_, 'ﾟ') if "ハヒフヘホ".contains(ch) => char::from_u32(ch as u32 + 2),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::map_case;

    #[test]
    fn turkic_case_mapping_uses_single_code_unit_dotted_pairs() {
        assert_eq!(map_case("İI", 2, true, &mut true), "iı");
        assert_eq!(map_case("iı", 1, true, &mut true), "İI");
        assert_eq!(
            map_case("İSTANBUL İZMİR KİLİS", 3, true, &mut true),
            "İstanbul İzmir Kilis"
        );
        assert_eq!(map_case("İI", 2, false, &mut true), "i\u{307}i");
    }

    #[test]
    fn turkic_lowercase_checks_combining_context_before_removing_the_dot() {
        let lower = |text| map_case(text, 2, true, &mut true);
        assert_eq!(lower("I\u{307}"), lower("İ"));
        assert_eq!(lower("I\u{323}\u{307}"), "i\u{323}");
        assert_eq!(lower("I\u{301}\u{307}"), "ı\u{301}\u{307}");
        assert_eq!(lower("I\u{307}\u{307}I X\u{307}"), "i\u{307}ı x\u{307}");
        assert_eq!(
            map_case("I\u{307}I\u{307} iI\u{307}", 3, true, &mut true),
            "I\u{307}i İi"
        );
        assert_eq!(map_case("I\u{307}", 2, false, &mut true), "i\u{307}");
    }
}
