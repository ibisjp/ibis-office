// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use crate::regional::Regional;
use crate::value::{Fault, Value};

/// Locale-independent General Number text. The caller applies the decimal separator.
pub(crate) fn general_number(value: &Value, windows_formats: bool) -> Result<String, Fault> {
    let (number, precision) = match value {
        Value::Single(value) => (f64::from(*value), 7),
        Value::Double(value) => (*value, 15),
        Value::Text(_) | Value::Utf16(_) | Value::ByteString(_) => (value.number()?, 15),
        _ if value.worksheet_number().is_some() => return Ok(value.text()),
        _ => return Ok(value.number()?.to_string()),
    };
    if !number.is_finite() {
        return Err(crate::value::OVERFLOW);
    }
    if number == 0. {
        return Ok("0".into());
    }
    let places = precision - 1;
    let scientific = format!("{number:.places$E}");
    let (mantissa, exponent) = scientific
        .split_once('E')
        .expect("finite scientific notation");
    let exponent: i32 = exponent.parse().expect("scientific exponent");
    let mantissa = mantissa.trim_end_matches('0').trim_end_matches('.');
    let fractional_digits = mantissa
        .split_once('.')
        .map_or(0, |(_, digits)| digits.len());
    let small_scientific = if windows_formats {
        exponent < 0 && fractional_digits as i32 - exponent > precision as i32
    } else {
        exponent < -4
    };
    if small_scientific || exponent >= precision as i32 {
        return Ok(format!("{mantissa}E{exponent:+03}"));
    }
    let places = (places as i32 - exponent) as usize;
    let mut rounded = format!("{number:.places$}");
    if places > 0 {
        let end = rounded.trim_end_matches('0').trim_end_matches('.').len();
        rounded.truncate(end);
    }
    Ok(rounded)
}

enum Token {
    Digit(bool),
    Decimal,
    Group,
    Percent,
    DateSeparator,
    TimeSeparator,
    Exponent {
        marker: char,
        plus: bool,
        digits: usize,
    },
    Literal(Vec<u16>),
}

pub(crate) struct NumericPicture {
    sections: Vec<Vec<Token>>,
    trailing_zeroes: usize,
}

/// A numeric picture consisting entirely of bracket directives uses General Number.
pub(crate) fn only_bracket_directives(mut picture: &str) -> bool {
    if picture.is_empty() {
        return false;
    }
    while let Some(directive) = picture.strip_prefix('[') {
        let Some((_, tail)) = directive.split_once(']') else {
            return false;
        };
        picture = tail;
    }
    picture.is_empty()
}

impl NumericPicture {
    pub(crate) fn parse(picture: &str) -> Option<Self> {
        Self::parse_units(&picture.encode_utf16().collect::<Vec<_>>())
    }

    pub(crate) fn parse_units(full: &[u16]) -> Option<Self> {
        // Required decimal places preserve their width when the precision wraps.
        let places = full
            .strip_prefix(&[b'0' as u16, b'.' as u16])
            .filter(|run| run.iter().all(|&unit| unit == b'0' as u16))
            .map_or(0, <[u16]>::len);
        let trailing_zeroes = places - places % 256;
        let mut picture = &full[..if trailing_zeroes > 0 {
            full.len() - trailing_zeroes
        } else {
            full.len().min(257)
        }];
        let mut sections = vec![Vec::new()];
        while let Some(&unit) = picture.first() {
            let (token, consumed) = match u8::try_from(unit).ok() {
                Some(ch @ (b'0' | b'#')) => (Token::Digit(ch == b'0'), 1),
                Some(b'.') => (Token::Decimal, 1),
                Some(b',') => (Token::Group, 1),
                Some(b'%') => (Token::Percent, 1),
                Some(b'/') => (Token::DateSeparator, 1),
                Some(b':') => (Token::TimeSeparator, 1),
                Some(ch @ (b'E' | b'e')) => {
                    let sign = picture.get(1).and_then(|&unit| u8::try_from(unit).ok());
                    if !matches!(sign, Some(b'+' | b'-')) {
                        if sections
                            .last()?
                            .iter()
                            .any(|token| matches!(token, Token::Digit(_)))
                        {
                            picture = &picture[1..];
                            continue;
                        }
                        return None;
                    }
                    let placeholders = picture[2..]
                        .iter()
                        .copied()
                        .take_while(|&unit| unit == b'0' as u16 || unit == b'#' as u16);
                    let count = placeholders.clone().count();
                    let digits = placeholders
                        .enumerate()
                        .find(|&(_, digit)| digit == b'0' as u16)
                        .map_or(1, |(first_required, _)| count - first_required);
                    (
                        Token::Exponent {
                            marker: char::from(ch),
                            plus: sign == Some(b'+'),
                            digits,
                        },
                        2 + count,
                    )
                }
                Some(b';') if sections.len() < 4 => {
                    sections.push(Vec::new());
                    picture = &picture[1..];
                    continue;
                }
                Some(b'"') => {
                    let end = 1 + picture[1..].iter().position(|&next| next == unit)?;
                    (Token::Literal(picture[1..end].to_vec()), end + 1)
                }
                Some(b'\\') => {
                    let len = escaped_literal_length(&picture[1..])? + 1;
                    (Token::Literal(picture[1..len].to_vec()), len)
                }
                Some(b'[') => {
                    let end = picture[1..].iter().position(|&unit| unit == b']' as u16)?;
                    picture = &picture[end + 2..];
                    continue;
                }
                Some(b'*') => {
                    let rest = &picture[1..];
                    picture = &rest[escaped_literal_length(rest).unwrap_or(0)..];
                    continue;
                }
                Some(
                    b'-' | b'+' | b'$' | b'(' | b')' | b' ' | b'_' | b'=' | b'~' | b'^' | b'|',
                ) => (Token::Literal(vec![unit]), 1),
                _ if unit > 0x7f => (Token::Literal(vec![unit]), 1),
                _ => return None,
            };
            sections.last_mut()?.push(token);
            picture = &picture[consumed..];
        }
        (sections.len() > 2
            || sections
                .iter()
                .flatten()
                .any(|token| !matches!(token, Token::Exponent { .. })))
        .then_some(Self {
            sections,
            trailing_zeroes,
        })
    }

    #[cfg(test)]
    pub(crate) fn format(
        &self,
        value: &Value,
        regional: &Regional,
    ) -> Result<Option<String>, Fault> {
        // limit-ok: format picture and output bounded by VBA string MAX_TEXT_BYTES
        self.format_units(value, regional)?
            .map(|value| match value {
                Value::Text(text) => Ok(text),
                _ => Err((5, "Format output contains isolated UTF-16 code units")),
            })
            .transpose()
    }

    pub(crate) fn format_units(
        &self,
        value: &Value,
        regional: &Regional,
    ) -> Result<Option<Value>, Fault> {
        // limit-ok: at most 1 recursive call for negative/section dispatch (<= 4 format sections)
        let null = matches!(value, Value::Null);
        if null && self.sections.len() < 4 {
            return Ok(None);
        }
        let zero = Value::Integer(0);
        let value = if null { &zero } else { value };
        let number = value.number()?;
        let selected = if null {
            3
        } else if number < 0. {
            1
        } else if number == 0. {
            2
        } else {
            0
        };
        let (section, dedicated) = self
            .sections
            .get(selected)
            .filter(|section| !section.is_empty())
            .map_or((&self.sections[0], false), |section| {
                (section, selected != 0)
            });
        let Some(start) = section
            .iter()
            .position(|token| matches!(token, Token::Digit(_) | Token::Decimal))
        else {
            return literal_section(section, regional).map(|units| Some(Value::from_utf16(units)));
        };
        let exponent_start = section[start..]
            .iter()
            .position(|token| matches!(token, Token::Exponent { .. }))
            .map_or(section.len(), |index| start + index);
        let end = section[..exponent_start]
            .iter()
            .rposition(numeric_token)
            .expect("numeric token exists")
            + 1;
        let after_mantissa = &section[end..];
        let scientific = after_mantissa
            .iter()
            .position(|token| matches!(token, Token::Exponent { .. }));
        let prefix = &section[..start];
        let number_tokens = &section[start..end];
        let decimal = number_tokens
            .iter()
            .position(|token| matches!(token, Token::Decimal));
        let (whole, fraction) = decimal.map_or((number_tokens, &[][..]), |point| {
            (&number_tokens[..point], &number_tokens[point + 1..])
        });
        let fraction_digits = fraction
            .iter()
            .filter(|token| matches!(token, Token::Digit(_)));
        let fraction_places = fraction_digits.clone().count();
        let percent_count = section
            .iter()
            .filter(|token| matches!(token, Token::Percent))
            .count();
        if whole
            .iter()
            .any(|token| !matches!(token, Token::Digit(_) | Token::Group) && !is_literal(token))
            || fraction
                .iter()
                .any(|token| !numeric_token(token) && !is_literal(token))
        {
            return Err((5, "Unsupported VBA numeric Format picture"));
        }

        let scale = whole
            .iter()
            .rev()
            .take_while(|token| matches!(token, Token::Group))
            .count();
        let grouping = whole[..whole.len() - scale]
            .iter()
            .any(|token| matches!(token, Token::Group));
        let min_fraction = fraction_digits
            .enumerate()
            .filter(|(_, token)| matches!(token, Token::Digit(true)))
            .last()
            .map(|(position, _)| position)
            .map_or(0, |position| position + 1);
        let shift = 2 * percent_count as i32 - 3 * scale as i32;
        let (rendered, exponent) = if scientific.is_some() {
            let whole_digits = whole
                .iter()
                .filter(|token| matches!(token, Token::Digit(_)))
                .count();
            if whole_digits + fraction_places == 0 {
                return Err((5, "Unsupported VBA scientific Format mantissa"));
            }
            let (mantissa, exponent) =
                scientific_parts(value, number, whole_digits, fraction_places, shift)?;
            (mantissa, Some(exponent))
        } else {
            (
                if let Some(text) = exact_number_text(value) {
                    exact_fixed(&text, fraction_places, shift)
                } else {
                    value.format_scaled_fixed(fraction_places as u32, shift)?
                },
                None,
            )
        };
        let magnitude = rendered.strip_prefix('-').unwrap_or(&rendered);
        if number != 0. && magnitude.bytes().all(|byte| matches!(byte, b'0' | b'.')) {
            return self.format_units(&Value::Integer(0), regional);
        }
        let (digits, fractional_digits) = magnitude.split_once('.').unwrap_or((magnitude, ""));
        let digits = if digits == "0" { "" } else { digits };
        let significant_fraction = fractional_digits
            .trim_end_matches('0')
            .len()
            .max(min_fraction);
        let mut result = Vec::new();
        if number < 0. && !dedicated {
            result.extend(regional.number_negative_sign().encode_utf16());
        }
        result.extend(literal_section(prefix, regional)?);
        render_digit_side(
            &mut result,
            &whole[..whole.len() - scale],
            digits,
            true,
            grouping,
            regional,
        )?;
        if decimal.is_some() {
            result.extend(regional.number_decimal_separator().encode_utf16());
        }
        render_digit_side(
            &mut result,
            fraction,
            &fractional_digits[..significant_fraction],
            false,
            false,
            regional,
        )?;
        if let (Some(index), Some(exponent)) = (scientific, exponent) {
            result.extend(literal_section(&after_mantissa[..index], regional)?);
            let mut suffix = after_mantissa[index..].iter().peekable();
            while let Some(token) = suffix.next() {
                let width = match *token {
                    Token::Exponent {
                        marker,
                        plus,
                        digits,
                    } => {
                        result.push(marker as u16);
                        if exponent < 0 || plus {
                            result.push(if exponent < 0 {
                                b'-' as u16
                            } else {
                                b'+' as u16
                            });
                        }
                        digits
                    }
                    Token::Digit(required) => {
                        let mut width = usize::from(required);
                        while let Some(Token::Digit(required)) = suffix.peek() {
                            width += usize::from(*required);
                            suffix.next();
                        }
                        width
                    }
                    _ => {
                        append_literal(&mut result, token, regional)?;
                        continue;
                    }
                };
                // Excel pads the scientific exponent to at most three digits.
                let width = width.min(3);
                result.extend(format!("{:0width$}", exponent.unsigned_abs()).encode_utf16());
            }
        } else {
            result.extend(literal_section(after_mantissa, regional)?);
        }
        result.extend(std::iter::repeat_n(b'0' as u16, self.trailing_zeroes));
        Ok(Some(Value::from_utf16(result)))
    }
}

fn scientific_parts(
    value: &Value,
    number: f64,
    whole: usize,
    fraction: usize,
    shift: i32,
) -> Result<(String, i32), Fault> {
    if !number.is_finite() {
        return Err(crate::value::OVERFLOW);
    }
    let places = whole + fraction;
    let text = match value {
        Value::Single(value) => value.abs().to_string(),
        _ => exact_number_text(value).unwrap_or_else(|| number.abs().to_string()),
    };
    let (mut digits, exponent) = exact_scientific(text.trim_start_matches('-'), places);
    if fraction != 0 {
        digits.insert(whole, '.');
    }
    let exponent = if number == 0. {
        0
    } else {
        exponent + shift - (whole as i32 - 1)
    };
    Ok((digits, exponent))
}

pub(crate) fn exact_number_text(value: &Value) -> Option<String> {
    match value {
        Value::Byte(_)
        | Value::Integer(_)
        | Value::Long(_)
        | Value::LongLong(_)
        | Value::Currency(_)
        | Value::Decimal(_) => Some(value.text()),
        _ => None,
    }
}

pub(crate) fn exact_fixed(text: &str, places: usize, shift: i32) -> String {
    // Place the decimal point in the digit sequence to avoid a fixed-point or
    // Double intermediate when a percentage exceeds the source type's range.
    let text = text.trim_start_matches('-');
    let whole = text.find('.').unwrap_or(text.len());
    let digits = text.bytes().filter(u8::is_ascii_digit).collect::<Vec<_>>();
    let retain = whole as i32 + shift + places as i32;
    let rounded = if retain < 0 {
        Vec::new()
    } else {
        round_decimal_digits(&digits, retain as usize)
    };
    let padding = (places + 1).saturating_sub(rounded.len());
    let mut text = "0".repeat(padding);
    text.extend(rounded.into_iter().map(char::from));
    let whole = text.len() - places;
    let excess_zeroes = text[..whole - 1]
        .bytes()
        .take_while(|&digit| digit == b'0')
        .count();
    text.drain(..excess_zeroes);
    if places != 0 {
        text.insert(text.len() - places, '.');
    }
    text
}

fn exact_scientific(text: &str, places: usize) -> (String, i32) {
    let whole = text.find('.').unwrap_or(text.len());
    let digits = text.bytes().filter(u8::is_ascii_digit).collect::<Vec<_>>();
    let Some(first) = digits.iter().position(|&digit| digit != b'0') else {
        return ("0".repeat(places), 0);
    };
    let mut exponent = whole as i32 - first as i32 - 1;
    let mut mantissa = round_decimal_digits(&digits[first..], places);
    if mantissa.len() > places {
        mantissa.truncate(places);
        exponent += 1;
    }
    (mantissa.into_iter().map(char::from).collect(), exponent)
}

fn round_decimal_digits(digits: &[u8], places: usize) -> Vec<u8> {
    let mut rounded = digits[..digits.len().min(places)].to_vec();
    rounded.resize(places, b'0');
    if digits.get(places).is_some_and(|&digit| digit >= b'5') {
        if let Some(index) = rounded.iter().rposition(|&digit| digit != b'9') {
            rounded[index] += 1;
            rounded[index + 1..].fill(b'0');
        } else {
            rounded.fill(b'0');
            rounded.insert(0, b'1');
        }
    }
    rounded
}

fn numeric_token(token: &Token) -> bool {
    matches!(token, Token::Digit(_) | Token::Decimal | Token::Group)
}

fn is_literal(token: &Token) -> bool {
    matches!(
        token,
        Token::Literal(_) | Token::Percent | Token::DateSeparator | Token::TimeSeparator
    )
}

fn append_literal(result: &mut Vec<u16>, token: &Token, regional: &Regional) -> Result<(), Fault> {
    match token {
        Token::Literal(literal) => result.extend_from_slice(literal),
        Token::Percent => result.push(b'%' as u16),
        Token::Group => result.push(b',' as u16),
        Token::Decimal => result.extend(regional.number_decimal_separator().encode_utf16()),
        Token::DateSeparator => {
            result.extend(regional.date_separator().encode_utf16())
        }
        Token::TimeSeparator => {
            result.extend(regional.time_separator().encode_utf16())
        }
        _ => return Err((5, "Unsupported literals in VBA Format picture")),
    }
    Ok(())
}

fn render_digit_side(
    result: &mut Vec<u16>,
    tokens: &[Token],
    digits: &str,
    right_aligned: bool,
    grouping: bool,
    regional: &Regional,
) -> Result<(), Fault> {
    let places = tokens
        .iter()
        .filter(|token| matches!(token, Token::Digit(_)))
        .count();
    let (extra, mut empty) = if right_aligned {
        (
            digits.len().saturating_sub(places),
            places.saturating_sub(digits.len()),
        )
    } else {
        (0, 0)
    };
    let leading_zeros = tokens
        .iter()
        .filter_map(|token| match token {
            Token::Digit(required) => Some(*required),
            _ => None,
        })
        .take(empty)
        .filter(|required| *required)
        .count();
    let mut remaining = digits.len() + leading_zeros;
    let total = remaining;
    let mut push_digit = |result: &mut Vec<u16>, digit| {
        if grouping
            && remaining != total
            && let Some(separator) = regional.number_group_separator(remaining)
        {
            result.extend(separator.encode_utf16());
        }
        result.push(digit as u16);
        remaining -= 1;
    };
    let (prefix, digits) = digits.split_at(extra);
    for digit in prefix.chars() {
        push_digit(result, digit);
    }
    let mut digits = digits.chars();
    for token in tokens {
        if let Token::Digit(required) = token {
            if empty != 0 {
                empty -= 1;
                if *required {
                    push_digit(result, '0');
                }
            } else if let Some(digit) = digits.next() {
                push_digit(result, digit);
            }
        } else if !matches!(token, Token::Group) {
            append_literal(result, token, regional)?;
        }
    }
    Ok(())
}

fn literal_section(tokens: &[Token], regional: &Regional) -> Result<Vec<u16>, Fault> {
    let mut result = Vec::new();
    for token in tokens {
        append_literal(&mut result, token, regional)?;
    }
    Ok(result)
}

pub(crate) fn escaped_literal_length(units: &[u16]) -> Option<usize> {
    let &first = units.first()?;
    let pair = (0xd800..=0xdbff).contains(&first)
        && units
            .get(1)
            .is_some_and(|low| (0xdc00..=0xdfff).contains(low));
    Some(1 + usize::from(pair))
}

enum TextToken<'a> {
    Character { pad: bool, count: usize },
    FillFromLeft,
    Upper,
    Lower,
    Literal(&'a [u16]),
}

pub(crate) struct TextPicture<'a> {
    sections: Vec<Vec<TextToken<'a>>>,
    invalid_literal: bool,
}

impl<'a> TextPicture<'a> {
    pub(crate) fn parse(mut picture: &'a [u16]) -> Option<Self> {
        let mut sections = vec![Vec::new()];
        let mut offset = 0;
        let mut invalid_literal = false;
        const SPECIAL: &[u16] = &[
            b'@' as u16,
            b'&' as u16,
            b'!' as u16,
            b'<' as u16,
            b'>' as u16,
            b';' as u16,
            b'"' as u16,
            b'\\' as u16,
        ];
        while let Some(&unit) = picture.first() {
            let (token, consumed) = match u8::try_from(unit).ok() {
                Some(ch @ (b'@' | b'&')) => {
                    let count = picture.iter().take_while(|&&next| next == unit).count();
                    (
                        TextToken::Character {
                            pad: ch == b'@',
                            count,
                        },
                        count,
                    )
                }
                Some(b'!') => (TextToken::FillFromLeft, 1),
                Some(b'<') => (TextToken::Lower, 1),
                Some(b'>') => (TextToken::Upper, 1),
                Some(b';') if sections.len() == 1 => {
                    sections.push(Vec::new());
                    offset += 1;
                    picture = &picture[1..];
                    continue;
                }
                Some(b'"') => {
                    let end = 1 + picture[1..].iter().position(|&next| next == unit)?;
                    (TextToken::Literal(&picture[1..end]), end + 1)
                }
                Some(b'\\') => {
                    let len = 1 + escaped_literal_length(&picture[1..])?;
                    (TextToken::Literal(&picture[1..len]), len)
                }
                _ => {
                    let end = picture[1..]
                        .iter()
                        .position(|next| SPECIAL.contains(next))
                        .map_or(picture.len(), |position| position + 1);
                    (TextToken::Literal(&picture[..end]), end)
                }
            };
            if matches!(token, TextToken::Literal(_)) && offset >= 255 {
                invalid_literal = true;
            }
            offset += consumed;
            sections.last_mut()?.push(token);
            picture = &picture[consumed..];
        }
        sections
            .first()?
            .iter()
            .any(|token| !matches!(token, TextToken::Literal(_)))
            .then_some(Self {
                sections,
                invalid_literal,
            })
    }

    pub(crate) fn format(
        &self,
        value: &Value,
        regional: &Regional,
        windows_formats: bool,
    ) -> Result<Value, Fault> {
        // limit-ok: format picture and output bounded by VBA string MAX_TEXT_BYTES
        if self.invalid_literal {
            return Err((5, "Invalid Format literal offset"));
        }
        if matches!(value, Value::Null) && self.sections.len() == 1 {
            return Ok(Value::Null);
        }
        let input = if matches!(value, Value::Null | Value::Empty) {
            std::borrow::Cow::Borrowed(&[][..])
        } else {
            value.utf16()
        };
        let section = if input.is_empty() {
            self.sections.get(1).unwrap_or(&self.sections[0])
        } else {
            &self.sections[0]
        };
        let left = section
            .iter()
            .any(|token| matches!(token, TextToken::FillFromLeft));
        let upper = section.iter().any(|t| matches!(t, TextToken::Upper));
        let lower = section.iter().any(|t| matches!(t, TextToken::Lower));
        let input = if upper != lower {
            apply_case(&input, upper, regional, windows_formats).into()
        } else {
            input
        };
        let placeholders: usize = section
            .iter()
            .map(|token| match token {
                TextToken::Character { count, .. } => *count,
                _ => 0,
            })
            .sum();
        // Alignment uses an eight-bit placeholder count even for longer text pictures.
        let placeholders = placeholders & 0xff;
        let mut spaces = if left {
            0
        } else {
            placeholders.saturating_sub(input.len())
        };
        // With ! Excel retains the rightmost code units when the input exceeds the mask.
        let start = if left {
            input.len().saturating_sub(placeholders)
        } else {
            0
        };
        let mut remaining = input[start..].iter().copied();
        let mut result = Vec::with_capacity(input.len());
        for token in section {
            match token {
                TextToken::Character { pad, count } => {
                    let leading = spaces.min(*count);
                    spaces -= leading;
                    if *pad {
                        result.extend(std::iter::repeat_n(u16::from(b' '), leading));
                    }
                    let copied = (count - leading).min(remaining.len());
                    result.extend(remaining.by_ref().take(copied));
                    if *pad {
                        result.extend(std::iter::repeat_n(
                            u16::from(b' '),
                            count - leading - copied,
                        ));
                    }
                }
                TextToken::Literal(literal) => result.extend_from_slice(literal),
                TextToken::Upper | TextToken::Lower | TextToken::FillFromLeft => {}
            }
        }
        result.extend(remaining);
        Ok(Value::from_utf16(result))
    }
}

fn apply_case(units: &[u16], upper: bool, regional: &Regional, windows_formats: bool) -> Vec<u16> {
    // limit-ok: input slice bounded by VBA string MAX_TEXT_BYTES
    let mut result = Vec::with_capacity(units.len());
    for decoded in char::decode_utf16(units.iter().copied()) {
        match decoded {
            Ok(ch) => {
                let start = result.len();
                if windows_formats && let Some(mapped) = regional.turkish_case(ch, upper) {
                    result.extend_from_slice(mapped.encode_utf16(&mut [0; 2]));
                } else if upper {
                    for c in ch.to_uppercase() {
                        result.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                    }
                } else {
                    for c in ch.to_lowercase() {
                        result.extend_from_slice(c.encode_utf16(&mut [0; 2]));
                    }
                }
                if windows_formats && result.len() - start != ch.len_utf16() {
                    result.truncate(start);
                    result.extend_from_slice(ch.encode_utf16(&mut [0; 2]));
                }
            }
            Err(error) => result.push(error.unpaired_surrogate()),
        }
    }
    // Format uses the original UTF-16 length even when Mac casing expands a character.
    result.truncate(units.len());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_picture_uses_turkish_dotted_pairs_in_the_windows_profile() {
        let turkish = Regional::from_locale(Some(&"tr-TR".parse().unwrap()));
        let english = Regional::from_locale(Some(&"en-US".parse().unwrap()));
        let uppercase: Vec<u16> = ">".encode_utf16().collect();
        let lowercase: Vec<u16> = "<".encode_utf16().collect();
        let upper = TextPicture::parse(&uppercase).unwrap();
        let lower = TextPicture::parse(&lowercase).unwrap();
        let input = Value::from_utf16(vec![u16::from(b'i'), 0x0131, 0xd800]);
        assert_eq!(
            upper
                .format(&input, &turkish, true)
                .unwrap()
                .utf16()
                .as_ref(),
            [0x0130, u16::from(b'I'), 0xd800]
        );
        assert_eq!(
            upper
                .format(&input, &english, true)
                .unwrap()
                .utf16()
                .as_ref(),
            [u16::from(b'I'), u16::from(b'I'), 0xd800]
        );
        assert_eq!(
            upper
                .format(&input, &turkish, false)
                .unwrap()
                .utf16()
                .as_ref(),
            [u16::from(b'I'), u16::from(b'I'), 0xd800]
        );
        assert_eq!(
            lower
                .format(&Value::Text("Iİ".into()), &turkish, true)
                .unwrap(),
            Value::Text("ıi".into())
        );
    }

    #[test]
    fn numeric_pictures_render_sections_containing_only_literals() {
        let output = crate::parse_module(
            r#"
Sub Example()
    Debug.Print Format$(11, """units"""), Format$(-11, """units""")
    Debug.Print Format$(0, "\0"), Format$(CDate(2.25), """date""")
    Debug.Print Format$(3, """credit"";""debit"""), Format$(-3, """credit"";""debit""")
    Debug.Print "[" & Format$(3, """""") & "]", IsNull(Format(Null, """units"""))
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Example", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            ["units\tunits", "0\tdate", "credit\tdebit", "[]\tTrue"]
        );
    }

    #[test]
    fn text_picture_preserves_surrogate_code_units_in_its_literals() {
        let evaluation = crate::parse_module(
            r#"
Sub Probe()
    Dim high As String, low As String, pictured As String
    high = ChrW(&HD800)
    low = ChrW(&HDC00)
    pictured = Format$("v", "@" & high & "!")
    Debug.Print Len(pictured), AscW(Mid$(pictured, 2, 1))
    pictured = Format$("v", "@" & Chr$(34) & low & Chr$(34))
    Debug.Print Len(pictured), AscW(Mid$(pictured, 2, 1))
    pictured = Format$("v", "@" & Chr$(92) & high & low)
    Debug.Print Len(pictured), AscW(Mid$(pictured, 2, 1)), AscW(Mid$(pictured, 3, 1))
    Debug.Print AscW(Format(Null, "@;" & high))
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Probe", &[])
        .unwrap();
        assert_eq!(
            evaluation.immediate_output,
            ["2\t-10240", "2\t-9216", "3\t-10240\t-9216", "-10240"]
        );
    }

    #[test]
    fn numeric_and_date_pictures_preserve_non_scalar_literals() {
        let result = crate::parse_module(
            r#"
Sub Probe()
    Dim high As String, low As String, actual As String
    high = ChrW(&HD800)
    low = ChrW(&HDC00)
    actual = Format$(7, "00" & Chr$(34) & high & Chr$(34))
    Debug.Print Len(actual), Left$(actual, 2), AscW(Mid$(actual, 3, 1))
    actual = Format$(#1/19/2024#, "yyyy" & Chr$(92) & low & "dd")
    Debug.Print Len(actual), Left$(actual, 4), AscW(Mid$(actual, 5, 1)), Right$(actual, 2)
    actual = Format(Null, "0;0;0;" & high)
    Debug.Print Len(actual), AscW(actual)
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Probe", &[])
        .unwrap();
        assert_eq!(
            result.immediate_output,
            ["3\t07\t-10240", "7\t2024\t-9216\t19", "1\t-10240",]
        );
    }

    #[test]
    fn integer_digit_placeholders_keep_their_positions_without_literals() {
        for (locale, value, picture, expected) in [
            ("sv-SE", -7., "0#", "−07"),
            ("sv-SE", -7., "0#;-0#", "-07"),
            ("en-US", 7., "0#", "07"),
            ("en-US", 7., r##"0""#"##, "07"),
            ("en-US", 123., "0#00", "0123"),
            ("en-US", 0., "0#", "0"),
            ("en-US", 0.25, "#.00", ".25"),
            ("fr-FR", 123.5, "0,###.0#", "0 123,5"),
            ("fr-FR", -123.5, "0,###.0#;(0,###.0#)", "(0 123,5)"),
        ] {
            let regional = Regional::from_locale(Some(&locale.parse().unwrap()));
            assert_eq!(
                NumericPicture::parse(picture)
                    .unwrap()
                    .format(&Value::Double(value), &regional)
                    .unwrap()
                    .as_deref(),
                Some(expected),
                "{locale}: {picture}",
            );
        }
    }

    #[test]
    fn grouped_pictures_preserve_embedded_literals_and_digit_alignment() {
        for (locale, value, picture, expected) in [
            ("en-US", 12_345.67, r#"##,##0\-00.00"#, "12,3-45.67"),
            ("fr-FR", 12_345.67, r#"##,##0"-"00.00"#, "12 3-45,67"),
            ("en-US", 1_234_567., r#"##,##0\-00.00"#, "1,234,5-67.00"),
            ("en-US", 12., r#"00,000"-"00"#, "0,000,0-12"),
            ("en-US", 12_345_678., r#"##,##0\-00,.0"#, "12,3-45.7"),
            ("en-US", 345.67, r#"##,##0\-00.00"#, "3-45.67"),
            ("en-US", 12_345.67, r#"#,##0.0"-"0"#, "12,345.6-7"),
        ] {
            let regional = Regional::from_locale(Some(&locale.parse().unwrap()));
            assert_eq!(
                NumericPicture::parse(picture)
                    .unwrap()
                    .format(&Value::Double(value), &regional)
                    .unwrap()
                    .as_deref(),
                Some(expected),
                "{locale}: {picture}",
            );
        }
    }

    #[test]
    fn long_required_decimal_runs_keep_width_and_wrap_rounding_precision() {
        let regional = Regional::from_locale(Some(&"en-US".parse().unwrap()));
        for value in [Value::Currency(125000), Value::Double(12.5)] {
            for (places, head) in [
                (100, "12.5"),
                (255, "12.5"),
                (256, "13."),
                (257, "12.5"),
                (512, "13."),
            ] {
                let mask = format!("0.{}", "0".repeat(places));
                let text = NumericPicture::parse(&mask)
                    .unwrap()
                    .format(&value, &regional)
                    .unwrap()
                    .unwrap();
                assert_eq!(text.len(), 3 + places);
                assert!(text.starts_with(head));
                assert!(text[head.len()..].bytes().all(|b| b == b'0'));
            }
        }
    }

    #[test]
    fn numeric_punctuation_and_scientific_midpoints_match_excel() {
        let output = crate::parse_module(
            r###"
Sub Example()
    Debug.Print Format$(12, "0.##"), Format$(0, "#.##"), Format$(12.3, "0.")
    Debug.Print Format$(12.3, ".00"), Format$(12.3, "."), Format$(12.3, "%")
    Debug.Print Format$(1234567, ",0"), Format$(1234567, "0,"), Format$(1234567, "0,,")
    Debug.Print Format$(1234567, "0,,0"), Format$(1234567, "0,0,.00")
    Debug.Print Format$(1.2, "0.0E+##"), Format$(12.3, "0.##"" kg"""), Format$(12, "0.##"" kg""")
    Debug.Print Format$(1250, "0.0E+0"), Format$(1250#, "0.0E+0"), Format$(-1250#, "0.0E+0")
    Debug.Print Format$(-12.3, "$0.0;;""zero""")
End Sub
"###,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke("Example", &[])
        .unwrap();
        assert_eq!(
            output.immediate_output,
            [
                "12.\t.\t12.",
                "12.30\t12.\t%",
                ",1234567\t1235\t1",
                "1,234,567\t1,234.57",
                "1.2E+0\t12.3 kg\t12. kg",
                "1.3E+3\t1.3E+3\t-1.3E+3",
                "-$12.3"
            ]
        );

        let french = Regional::from_locale(Some(&"fr-FR".parse().unwrap()));
        assert_eq!(
            NumericPicture::parse("0.##")
                .unwrap()
                .format(&Value::Double(12.), &french)
                .unwrap()
                .as_deref(),
            Some("12,")
        );
    }

    #[test]
    fn numeric_null_section_uses_placeholders_and_inherits_an_empty_section() {
        struct English;
        impl crate::Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let output = crate::parse_module(
            r#"
Sub Main()
    Dim quote As String, fallback As String
    quote = Chr$(34)
    fallback = quote & "missing" & quote & ";0;0;"
    Debug.Print Format(Null, fallback)
    Debug.Print "[" & Format(Null, fallback & quote & quote) & "]"
    Debug.Print Format(Null, "00;0;0;")
    Debug.Print "[" & Format(Null, "0;0;0;#.00") & "]"
    Debug.Print "[" & Format(Null, "0;0;0;#") & "]"
    Debug.Print IsNull(Format(Null, "0;0;0"))
    On Error Resume Next
    Debug.Print Format$(Null, fallback)
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut English)
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["missing", "[]", "00", "[.00]", "[]", "True", "94"]);
    }

    #[test]
    fn fixed_pictures_scale_exact_values_without_rounding_to_source_capacity() {
        let regional = Regional::from_locale(Some(&"en-US".parse().unwrap()));
        let decimal = rust_decimal::Decimal::MAX;
        for (value, picture, expected) in [
            (
                Value::Decimal(decimal),
                "0.00%",
                "7922816251426433759354395033500.00%",
            ),
            (
                Value::Decimal(-decimal),
                "0.00%",
                "-7922816251426433759354395033500.00%",
            ),
            (
                Value::Currency(1),
                "0,,,,,,,,,.0000000000000000000000000000000",
                "0.0000000000000000000000000000001",
            ),
            (Value::LongLong(i64::MIN), "0,,.0", "-9223372036854.8"),
            (Value::Currency(-5), "0.000", "-0.001"),
            (Value::Currency(49), "0.00", "0.00"),
            (Value::Currency(99_995), "0.000", "10.000"),
        ] {
            assert_eq!(
                NumericPicture::parse(picture)
                    .unwrap()
                    .format(&value, &regional)
                    .unwrap()
                    .as_deref(),
                Some(expected),
                "{value:?}: {picture}",
            );
        }
    }

    #[test]
    fn fixed_numeric_pictures_preserve_floating_digits_beyond_decimal_scale() {
        struct English;
        impl crate::Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let output = crate::parse_module(
            r#"
Sub Main()
    Debug.Print Format$(1E-30#, "0." & String$(32, "0"))
    Debug.Print Format$(-1E-30#, "0." & String$(32, "0"))
    Debug.Print Format$(1E-31!, "0." & String$(32, "0"))
    Debug.Print FormatNumber(1.23456789E-27#, 36, vbTrue, vbFalse, vbFalse)
    Debug.Print Format$(1E-30#, "0." & String$(28, "0"))
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut English)
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                format!("0.{}100", "0".repeat(29)),
                format!("-0.{}100", "0".repeat(29)),
                format!("0.{}10", "0".repeat(30)),
                format!("0.{}1234567890", "0".repeat(26)),
                format!("0.{}", "0".repeat(28)),
            ]
        );
    }

    #[test]
    fn scaled_fixed_pictures_preserve_finite_magnitudes_and_named_decimal_percent() {
        struct English;
        impl crate::Host for English {
            fn comparison_locale(&self) -> Option<&str> {
                Some("en-US")
            }
        }
        let output = crate::parse_module(
            r#"
Sub Main()
    Debug.Print Format$(1E-307#, "0.0" & String$(155, "%"))
    Debug.Print Format$(1E300#, "0" & String$(117, ",") & "." & String$(53, "0"))
    Debug.Print Format$(1E-30#, "0.000000" & String$(12, "%"))
    Debug.Print Format$(CDec("79228162514264337593543950335"), "Percent")
    Debug.Print FormatPercent(CDec("-79228162514264337593543950335"), 2, , vbFalse, vbFalse)
    On Error Resume Next
    Debug.Print Format$(1E308#, "0%")
    Debug.Print Err.Number
End Sub
"#,
        )
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut English)
        .unwrap()
        .immediate_output;
        assert_eq!(
            output,
            [
                format!("1000.0{}", "%".repeat(155)),
                format!("0.{}100", "0".repeat(50)),
                format!("0.000001{}", "%".repeat(12)),
                "7922816251426433759354395033500.00%".into(),
                "-7922816251426433759354395033500.00%".into(),
                "6".into(),
            ]
        );
    }

    #[test]
    fn named_scientific_format_handles_exact_midpoints() {
        struct French;
        impl crate::Host for French {
            fn comparison_locale(&self) -> Option<&str> {
                Some("fr-FR")
            }
        }
        let output = crate::parse_module(r#"
Sub Main()
    Debug.Print Format$(CCur(9.995), "Scientific")
    Debug.Print Format$(CDec("-1,005"), "Scientific")
    Debug.Print Format$(CDec("0,0000000000000000000000000001"), "Scientific")
    Debug.Print Format$(0, "Scientific"), Format$("article", "Scientific")
End Sub
"#)
        .unwrap()
        .load()
        .unwrap()
        .invoke_with_host("Main", &[], &mut French)
        .unwrap()
        .immediate_output;
        assert_eq!(output, ["1,00E+01", "-1,01E+00", "1,00E-28", "0,00E+00\tarticle"]);
    }

    #[test]
    fn scientific_pictures_preserve_literals_around_the_mantissa_and_exponent() {
        let regional = Regional::from_locale(Some(&"en-US".parse().unwrap()));
        for (value, picture, expected) in [
            (1234.5, r#"0"-"0.0E+00"#, "1-2.3E+02"),
            (0.01234, r#"0.0" "e-00" kg""#, "1.2 e-02 kg"),
            (-1234.5, r#"0.0E+00;("m="0.0":"E+00)"#, "(m=1.2:E+03)"),
        ] {
            assert_eq!(
                NumericPicture::parse(picture)
                    .unwrap()
                    .format(&Value::Double(value), &regional)
                    .unwrap()
                    .as_deref(),
                Some(expected),
            );
        }
    }
}
