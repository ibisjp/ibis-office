// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{cmp::Ordering, iter::Peekable, ops::RangeInclusive};

use crate::{
    Value,
    collation::{TextCollator, compare_chars},
    value::Fault,
};

const INVALID: Fault = (93, "Invalid pattern string");
const LIMIT: Fault = (28, "VBA Like comparison limit exceeded");
const MAX_COMPARISONS: usize = 4_000_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Unit {
    Character(char),
    Surrogate(u16),
    TrailingByte(u8),
}

impl Unit {
    fn compare(self, right: Self, text: Option<&TextCollator>) -> Ordering {
        if let (Self::Character(left), Self::Character(right)) = (self, right) {
            return compare_chars(left, right, text);
        }
        let key = |unit| match unit {
            Self::Character(ch) => u32::from(ch),
            Self::Surrogate(unit) => u32::from(unit),
            Self::TrailingByte(byte) => 0x11_0000 + u32::from(byte),
        };
        key(self).cmp(&key(right))
    }
}

enum Element {
    Literal(Unit),
    Single,
    Digit,
    Any,
    Empty,
    Set(bool, Vec<RangeInclusive<Unit>>),
}

impl Element {
    fn next(
        pattern: &mut Peekable<impl Iterator<Item = Unit>>,
        text: Option<&TextCollator>,
    ) -> Result<Option<Self>, Fault> {
        Ok(Some(match pattern.next() {
            None => return Ok(None),
            Some(Unit::Character('*')) => Self::Any,
            Some(Unit::Character('?')) => Self::Single,
            Some(Unit::Character('#')) => Self::Digit,
            Some(Unit::Character('[')) => Self::set(pattern, text)?,
            Some(ch) => Self::Literal(ch),
        }))
    }

    fn set(
        pattern: &mut Peekable<impl Iterator<Item = Unit>>,
        text: Option<&TextCollator>,
    ) -> Result<Self, Fault> {
        let closing = Unit::Character(']');
        let hyphen = Unit::Character('-');
        if pattern.next_if_eq(&closing).is_some() {
            return Ok(Self::Empty);
        }
        let negated = pattern.next_if_eq(&Unit::Character('!')).is_some();
        let mut ranges = Vec::new();
        if pattern.next_if_eq(&hyphen).is_some() {
            ranges.push(hyphen..=hyphen);
        }
        while let Some(first) = pattern.next() {
            match first {
                Unit::Character(']') => return Ok(Self::Set(negated, ranges)),
                Unit::Character('-') if pattern.peek() == Some(&closing) => {
                    ranges.push(hyphen..=hyphen)
                }
                Unit::Character('-') => return Err(INVALID),
                first => {
                    let last = if pattern.next_if_eq(&hyphen).is_some() {
                        if pattern.peek() == Some(&closing) {
                            ranges.push(hyphen..=hyphen);
                            first
                        } else {
                            pattern
                                .next()
                                .filter(|last| {
                                    *last != hyphen && !last.compare(first, text).is_lt()
                                })
                                .ok_or(INVALID)?
                        }
                    } else {
                        first
                    };
                    ranges.push(first..=last);
                }
            }
        }
        Err(INVALID)
    }

    fn matches(
        &self,
        ch: Unit,
        budget: &mut usize,
        text: Option<&TextCollator>,
    ) -> Result<bool, Fault> {
        let cost = match self {
            Self::Set(_, ranges) => 1 + ranges.len(),
            _ => 1,
        };
        *budget = budget.checked_sub(cost).ok_or(LIMIT)?;
        Ok(match self {
            Self::Literal(expected) => expected.compare(ch, text).is_eq(),
            Self::Single => true,
            Self::Digit => matches!(ch, Unit::Character('0'..='9')),
            Self::Set(negated, ranges) => {
                ranges.iter().any(|range| {
                    !ch.compare(*range.start(), text).is_lt()
                        && !ch.compare(*range.end(), text).is_gt()
                }) != *negated
            }
            Self::Any | Self::Empty => unreachable!(),
        })
    }
}

pub(crate) fn matches(
    source: &Value,
    pattern: &Value,
    text: Option<&TextCollator>,
) -> Result<bool, Fault> {
    fn units<'a>(text: &'a Value, utf16: &'a [u16]) -> impl Iterator<Item = Unit> + 'a {
        let trailing = match text {
            Value::ByteString(bytes) => bytes.as_chunks::<2>().1.first().copied(),
            _ => None,
        };
        char::decode_utf16(utf16.iter().copied())
            .map(|unit| match unit {
                Ok(ch) => Unit::Character(ch),
                Err(error) => Unit::Surrogate(error.unpaired_surrogate()),
            })
            .chain(trailing.map(Unit::TrailingByte))
    }

    let source_units = source.utf16();
    let pattern_units = pattern.utf16();
    let mut source = units(source, &source_units);
    let mut pattern = units(pattern, &pattern_units).peekable();
    let mut budget = MAX_COMPARISONS;
    while let Some(element) = Element::next(&mut pattern, text)? {
        match element {
            Element::Empty => {}
            Element::Any => {
                // VBA validates the suffix as soon as it reaches the first *.
                let mut suffix = vec![Element::Any];
                while let Some(element) = Element::next(&mut pattern, text)? {
                    if !matches!(element, Element::Empty) {
                        suffix.push(element);
                    }
                }
                return match_suffix(&source.collect::<Vec<_>>(), &suffix, &mut budget, text);
            }
            element => {
                let Some(ch) = source.next() else {
                    return Ok(false);
                };
                if !element.matches(ch, &mut budget, text)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(source.next().is_none())
}

fn match_suffix(
    source: &[Unit],
    pattern: &[Element],
    budget: &mut usize,
    text: Option<&TextCollator>,
) -> Result<bool, Fault> {
    let mut cursor = 0;
    let mut index = 0;
    let mut retry = (0, 0);
    loop {
        match pattern.get(index) {
            Some(Element::Any) => retry = (cursor, index + 1),
            Some(element)
                if cursor < source.len() && element.matches(source[cursor], budget, text)? =>
            {
                cursor += 1;
            }
            None if cursor == source.len() => return Ok(true),
            _ if retry.0 == source.len() => return Ok(false),
            _ => {
                retry.0 += 1;
                cursor = retry.0;
                index = retry.1;
                continue;
            }
        }
        index += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_wildcard_backtracking_on_long_inputs() {
        let source = Value::Text("a".repeat(6_000));
        let pattern = Value::Text(format!("*{}b", "a".repeat(3_000)));
        assert_eq!(matches(&source, &pattern, None), Err(LIMIT));
        assert_eq!(
            matches(&source, &Value::Text("*aaa".into()), None),
            Ok(true)
        );
    }
}
