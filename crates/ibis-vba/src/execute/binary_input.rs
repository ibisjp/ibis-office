// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::io::{ErrorKind, Read, Seek, SeekFrom};

use crate::Value;
use crate::syntax::Type;
use crate::value::{Fault, MAX_TEXT_BYTES, MISMATCH, OVERFLOW};

pub(super) const PAST_END: Fault = (62, "Input past end of file");
pub(super) const BAD_RECORD: Fault = (59, "Bad record length");
pub(super) const DEVICE_ERROR: Fault = (57, "Device I/O error");
const MAX_BINARY_ARRAY_CELLS: usize = 65_536;

pub(super) fn file_error(error: std::io::Error) -> Fault {
    if error.kind() == ErrorKind::UnexpectedEof {
        PAST_END
    } else {
        DEVICE_ERROR
    }
}

pub(super) fn read_file(
    input: &mut (impl Read + Seek + ?Sized),
    offset: Option<u64>,
    record_length: Option<u32>,
    decode: impl FnOnce(&mut dyn Read, bool) -> Result<Value, Fault>,
) -> Result<Value, Fault> {
    let offset = if let Some(offset) = offset {
        input.seek(SeekFrom::Start(offset)).map_err(file_error)?
    } else {
        input.stream_position().map_err(file_error)?
    };
    if let Some(length) = record_length {
        let mut bytes = Vec::with_capacity(length as usize);
        input
            .take(u64::from(length))
            .read_to_end(&mut bytes)
            .map_err(file_error)?;
        let value = decode(&mut bytes.as_slice(), true).map_err(|error| {
            if error == PAST_END && bytes.len() == length as usize {
                BAD_RECORD
            } else {
                error
            }
        })?;
        input
            .seek(SeekFrom::Start(offset + u64::from(length)))
            .map_err(file_error)?;
        Ok(value)
    } else {
        decode(&mut input.take(MAX_TEXT_BYTES as u64), false)
    }
}

fn read_bytes<const N: usize>(input: &mut dyn Read) -> Result<[u8; N], Fault> {
    let mut buffer = [0; N];
    input.read_exact(&mut buffer).map_err(file_error)?;
    Ok(buffer)
}

pub(super) fn read_dynamic_array(
    input: &mut dyn Read,
    element: &Type,
    encoding: &'static encoding_rs::Encoding,
) -> Result<Value, Fault> {
    // limit-ok: array rank validated <= 60 (VBA maximum dimensions)
    let rank = u16::from_le_bytes(read_bytes(input)?);
    if rank == 0 {
        return Ok(Value::Array(Box::new(crate::VbaArray::new(
            element.clone(),
            Vec::new(),
        ))));
    }
    if rank > 60 {
        return Err(BAD_RECORD);
    }
    let mut bounds = Vec::with_capacity(usize::from(rank));
    for _ in 0..rank {
        let count = u32::from_le_bytes(read_bytes(input)?);
        let lower = i32::from_le_bytes(read_bytes(input)?);
        let upper =
            i32::try_from(i64::from(lower) + i64::from(count) - 1).map_err(|_| BAD_RECORD)?;
        bounds.push((lower, upper));
    }
    read_array(input, element, &bounds, true, encoding)
}

pub(super) fn read_array(
    input: &mut dyn Read,
    element: &Type,
    bounds: &[(i32, i32)],
    length_prefixed_strings: bool,
    encoding: &'static encoding_rs::Encoding,
) -> Result<Value, Fault> {
    if bounds.is_empty()
        || matches!(element, Type::Array(..) | Type::Object | Type::Class(_))
        || !length_prefixed_strings && *element == Type::String
    {
        return Err(MISMATCH);
    }
    let size = bounds
        .iter()
        .try_fold(1usize, |size, &(lo, hi)| {
            let length = usize::try_from(i64::from(hi) - i64::from(lo) + 1).ok()?;
            size.checked_mul(length)
        })
        .ok_or((28, "Binary input array exceeds its size limit"))?;
    if size > MAX_BINARY_ARRAY_CELLS {
        return Err((28, "Binary input array exceeds its size limit"));
    }
    let mut array = crate::array::VbaArray::new(element.clone(), bounds.to_vec());
    for indexes in crate::array::indices(bounds) {
        let value = read_value(input, element, 0, length_prefixed_strings, encoding)?;
        array.insert(indexes, value)?;
    }
    Ok(Value::Array(Box::new(array)))
}

pub(super) fn read_value(
    input: &mut dyn Read,
    kind: &Type,
    current_string_length: usize,
    length_prefixed: bool,
    encoding: &'static encoding_rs::Encoding,
) -> Result<Value, Fault> {
    Ok(match kind {
        Type::Byte => Value::Byte(read_bytes::<1>(input)?[0]),
        Type::Integer => Value::Integer(i16::from_le_bytes(read_bytes(input)?)),
        Type::Long => Value::Long(i32::from_le_bytes(read_bytes(input)?)),
        Type::LongLong => Value::LongLong(i64::from_le_bytes(read_bytes(input)?)),
        Type::Currency => Value::Currency(i64::from_le_bytes(read_bytes(input)?)),
        Type::Boolean => Value::Boolean(i16::from_le_bytes(read_bytes(input)?) != 0),
        Type::Single => {
            let value = f32::from_le_bytes(read_bytes(input)?);
            if !value.is_finite() {
                return Err(OVERFLOW);
            }
            Value::Single(value)
        }
        Type::Double | Type::Date => {
            let value = f64::from_le_bytes(read_bytes(input)?);
            if !value.is_finite() {
                return Err(OVERFLOW);
            }
            if *kind == Type::Date {
                crate::date::calendar_day(value)?;
                Value::Date(value)
            } else {
                Value::Double(value)
            }
        }
        Type::String | Type::FixedString(_) => {
            let bytes = match kind {
                Type::FixedString(length) => *length,
                _ if length_prefixed => usize::from(u16::from_le_bytes(read_bytes(input)?)),
                _ => current_string_length,
            };
            if bytes > MAX_TEXT_BYTES {
                return Err((14, "VBA string exceeds the input limit"));
            }
            let mut buffer = vec![0; bytes];
            input.read_exact(&mut buffer).map_err(file_error)?;
            let (string, _) = encoding.decode_without_bom_handling(&buffer);
            Value::Text(string.into_owned())
        }
        Type::Variant => {
            let tag = i16::from_le_bytes(read_bytes(input)?);
            return match tag {
                0 => Ok(Value::Empty),
                1 => Ok(Value::Null),
                10 => Ok(Value::Error(u16::from_le_bytes(read_bytes(input)?))),
                _ => {
                    let subtype = Type::from_automation_code(tag)
                        .filter(|kind| !matches!(kind, Type::Variant | Type::Object))
                        .ok_or(MISMATCH)?;
                    read_value(input, &subtype, current_string_length, true, encoding)
                }
            };
        }
        Type::Record(layout) => {
            let Value::Record(mut record) = Value::default_for(kind) else {
                unreachable!()
            };
            for (index, (_, kind)) in layout.fields.iter().enumerate() {
                let value = match kind {
                    Type::Array(element, bounds) if bounds.is_empty() => {
                        read_dynamic_array(input, element, encoding)?
                    }
                    Type::Array(element, bounds) => {
                        read_array(input, element, bounds, true, encoding)?
                    }
                    _ => read_value(input, kind, 0, true, encoding)?,
                };
                record.write(index, value);
            }
            Value::Record(record)
        }
        Type::Object | Type::Class(_) | Type::Array(..) => return Err(MISMATCH),
    })
}

pub(super) fn encode(
    value: &Value,
    declared: Option<&Type>,
    random: bool,
    encoding: &'static encoding_rs::Encoding,
) -> Result<Vec<u8>, Fault> {
    let mut bytes = Vec::new();
    if let Value::Array(array) = value {
        let Some(Type::Array(element, dimensions)) = declared else {
            return Err(MISMATCH);
        };
        if random && dimensions.is_empty() {
            let rank = u16::try_from(array.bounds().len()).map_err(|_| BAD_RECORD)?;
            if rank > 60 {
                return Err(BAD_RECORD);
            }
            bytes.extend(rank.to_le_bytes());
            for &(lower, upper) in array.bounds() {
                let length = u32::try_from(i64::from(upper) - i64::from(lower) + 1)
                    .map_err(|_| BAD_RECORD)?;
                bytes.extend(length.to_le_bytes());
                bytes.extend(lower.to_le_bytes());
            }
        }
        if matches!(**element, Type::Array(..) | Type::Class(_) | Type::Object)
            || !random && **element == Type::String
        {
            return Err(MISMATCH);
        }
        for (index, indexes) in array.indices().enumerate() {
            if index >= MAX_BINARY_ARRAY_CELLS || bytes.len() > MAX_TEXT_BYTES {
                return Err((14, "VBA binary output record exceeds its size limit"));
            }
            encode_value(
                &mut bytes,
                &array.get(&indexes)?,
                Some(element),
                random,
                encoding,
            )?;
        }
    } else {
        encode_value(&mut bytes, value, declared, random, encoding)?;
    }
    if bytes.len() > MAX_TEXT_BYTES {
        return Err((14, "VBA binary output record exceeds its size limit"));
    }
    Ok(bytes)
}

fn encode_value(
    bytes: &mut Vec<u8>,
    value: &Value,
    declared: Option<&Type>,
    length_prefixed: bool,
    encoding: &'static encoding_rs::Encoding,
) -> Result<(), Fault> {
    let variant = declared == Some(&Type::Variant);
    if variant {
        let tag = value.type_code();
        if !matches!(tag, 0 | 1 | 10)
            && Type::from_automation_code(tag)
                .is_none_or(|kind| matches!(kind, Type::Object | Type::Variant))
        {
            return Err(MISMATCH);
        }
        bytes.extend(tag.to_le_bytes());
    }
    match value {
        Value::Record(record) => {
            if !matches!(declared, Some(Type::Record(expected)) if expected == &record.layout) {
                return Err(MISMATCH);
            }
            for (index, (_, kind)) in record.layout.fields.iter().enumerate() {
                let field = record.read(index);
                if matches!(kind, Type::Array(..)) {
                    bytes.extend(encode(&field, Some(kind), true, encoding)?);
                } else {
                    encode_value(bytes, &field, Some(kind), true, encoding)?;
                }
                if bytes.len() > MAX_TEXT_BYTES {
                    return Err((14, "VBA binary output record exceeds its size limit"));
                }
            }
        }
        Value::Empty | Value::Null if variant => {}
        Value::Error(code) if variant => bytes.extend(code.to_le_bytes()),
        Value::Byte(number) => bytes.push(*number),
        Value::Integer(number) => bytes.extend(number.to_le_bytes()),
        Value::Long(number) => bytes.extend(number.to_le_bytes()),
        Value::LongLong(number) | Value::Currency(number) => bytes.extend(number.to_le_bytes()),
        Value::Single(number) if number.is_finite() => bytes.extend(number.to_le_bytes()),
        Value::Double(number) | Value::Date(number) if number.is_finite() => {
            bytes.extend(number.to_le_bytes());
        }
        Value::Boolean(value) => bytes.extend((if *value { -1_i16 } else { 0 }).to_le_bytes()),
        value if value.is_string() => {
            let ansi = crate::string_conversion::to_ansi(value, encoding)?;
            let text = ansi.string_bytes();
            if let Some(Type::FixedString(length)) = declared {
                if text.len() > *length {
                    return Err((59, "The encoded string exceeds its fixed-width field"));
                }
                bytes.extend_from_slice(&text);
                bytes.resize(bytes.len() + length - text.len(), b' ');
            } else {
                if variant || length_prefixed {
                    let length = u16::try_from(text.len()).map_err(|_| BAD_RECORD)?;
                    bytes.extend(length.to_le_bytes());
                }
                bytes.extend_from_slice(&text);
            }
        }
        _ => return Err(MISMATCH),
    }
    Ok(())
}
