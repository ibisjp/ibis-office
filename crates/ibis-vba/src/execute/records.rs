// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use super::{
    Argument, Binding, Expression, RecordField, Run, RuntimeError, Slots, Type, Value, new_slot,
};
use std::{collections::BTreeMap, rc::Rc, sync::Arc};

impl Run<'_> {
    pub(super) fn copy_record_layout(
        &self,
        value: Value,
        target: &Type,
    ) -> Result<Value, RuntimeError> {
        let Value::Record(record) = &value else {
            return Err(self.fail(13, "LSet requires two user-defined type variables"));
        };
        let source = Type::Record(record.layout.clone());
        let mut layouts = BTreeMap::new();
        let (from_size, _) =
            memory_layout(&source, &mut layouts).map_err(|fault| self.fault(fault))?;
        let (to_size, _) =
            memory_layout(target, &mut layouts).map_err(|fault| self.fault(fault))?;
        if from_size != to_size {
            return Err(self.fail(13, "LSet record layouts must have the same size"));
        }
        if from_size > crate::value::MAX_TEXT_BYTES {
            return Err(self.fail(14, "LSet record exceeds the size limit"));
        }
        let mut buffer = vec![0; from_size];
        encode_memory(&value, &source, &mut buffer, &mut layouts)
            .map_err(|fault| self.fault(fault))?;
        decode_memory(target, &buffer, &mut layouts).map_err(|fault| self.fault(fault))
    }

    pub(super) fn record_length(&self, value: Value, bytes: bool) -> Result<Value, RuntimeError> {
        let Value::Record(record) = &value else {
            unreachable!()
        };
        let length = if bytes {
            memory_layout(&Type::Record(record.layout.clone()), &mut BTreeMap::new())
                .map(|(size, _)| size)
        } else {
            let kind = Type::Record(record.layout.clone());
            super::binary_input::encode(&value, Some(&kind), true, self.ansi_encoding()?)
                .map(|buffer| buffer.len())
        }
        .map_err(|fault| self.fault(fault))?;
        i32::try_from(length)
            .map(Value::Long)
            .map_err(|_| self.fault(crate::value::OVERFLOW))
    }

    pub(super) fn record_member(
        &mut self,
        scope: &mut Slots,
        object: &Expression,
        name: &str,
        indexes: &[Expression],
    ) -> Result<Argument, RuntimeError> {
        let argument = self.argument(scope, object)?;
        let mut receivers = Vec::new();
        let argument = self.bind_reference_argument(argument, &mut receivers)?;
        let owner = match &argument {
            Argument::Variable(binding) if !binding.slot.borrow().read_only => {
                Some(binding.slot.clone())
            }
            _ => None,
        };
        let Value::Record(record) = self.read_argument(argument)? else {
            return Err(self.fail(13, "Expected a user-defined type"));
        };
        let (index, kind) = record
            .layout
            .field(name)
            .ok_or_else(|| self.fail(438, format!("Unknown user-defined type field {name}")))?;
        if let Some(owner) = owner {
            let previous = owner
                .borrow()
                .record_aliases
                .get(&index)
                .and_then(std::rc::Weak::upgrade);
            let slot = previous.unwrap_or_else(|| {
                let slot = new_slot(kind.clone(), Value::Empty);
                slot.borrow_mut().record_field = Some(RecordField {
                    owner: owner.clone(),
                    index,
                    _receivers: receivers,
                });
                owner
                    .borrow_mut()
                    .record_aliases
                    .insert(index, Rc::downgrade(&slot));
                slot
            });
            if indexes.is_empty() {
                Ok(Argument::Variable(Binding::from(slot)))
            } else {
                self.array_element_argument(scope, slot, indexes, None)
            }
        } else if !indexes.is_empty() {
            self.read_indexed_value(scope, record.read(index), indexes)
                .map(Argument::Value)
        } else {
            Ok(Argument::Value(record.read(index)))
        }
    }

    pub(super) fn set_record_member(
        &mut self,
        scope: &mut Slots,
        object: &Expression,
        name: &str,
        indexes: &[Expression],
        value: Value,
        reference: bool,
    ) -> Result<(), RuntimeError> {
        let Argument::Variable(binding) = self.record_member(scope, object, name, &[])? else {
            return Err(self.fail(438, "A temporary record field is not writable"));
        };
        let kind = binding.declared_kind();
        if indexes.is_empty() {
            let value = self.coerce_record_field(value, &kind, reference)?;
            return binding
                .slot
                .borrow_mut()
                .write(value)
                .map_err(|fault| self.fault(fault));
        }
        let indexes = self.array_indexes(scope, indexes)?;
        let mut slot = binding.slot.borrow_mut();
        let Some(array) = slot.array_contents() else {
            return Err(self.fail(13, "Expected a user-defined type array field"));
        };
        let value = self.coerce_record_field(value, &array.element, reference)?;
        drop(array);
        slot.put_array_element(indexes, value)
            .map_err(|fault| self.fault(fault))
    }

    fn coerce_record_field(
        &self,
        value: Value,
        kind: &Type,
        reference: bool,
    ) -> Result<Value, RuntimeError> {
        if reference && !matches!(kind, Type::Variant | Type::Class(_) | Type::Object) {
            return Err(self.fail(13, "This record field cannot store an object reference"));
        }
        if !reference && matches!(kind, Type::Object | Type::Class(_)) {
            return Err(self.fail(424, "An object record field requires Set"));
        }
        self.coerce(value, kind)
    }
}

type Layouts = BTreeMap<*const crate::syntax::RecordType, (usize, usize)>;

fn align(size: usize, alignment: usize) -> Result<usize, crate::value::Fault> {
    size.checked_add(alignment - 1)
        .map(|size| size & !(alignment - 1))
        .ok_or(crate::value::OVERFLOW)
}

fn layout_fields<'a>(
    record: &'a crate::syntax::RecordType,
    layouts: &mut Layouts,
) -> Result<Vec<(&'a Type, std::ops::Range<usize>)>, crate::value::Fault> {
    let mut offset = 0;
    record
        .fields
        .iter()
        .map(|(_, kind)| {
            let (size, alignment) = memory_layout(kind, layouts)?;
            let start = align(offset, alignment)?;
            offset = start.checked_add(size).ok_or(crate::value::OVERFLOW)?;
            Ok((kind, start..offset))
        })
        .collect()
}

const POINTER_LAYOUT: crate::value::Fault = (
    13,
    "LSet cannot copy a record containing references or dynamic storage",
);

fn encode_memory(
    value: &Value,
    kind: &Type,
    bytes: &mut [u8],
    layouts: &mut Layouts,
) -> Result<(), crate::value::Fault> {
    // limit-ok: RecordType nesting capped at depth <= 32 in syntax.rs
    match (value, kind) {
        (_, Type::String | Type::Object | Type::Variant | Type::Class(_)) => {
            return Err(POINTER_LAYOUT);
        }
        (Value::Record(value), Type::Record(record)) => {
            for (index, (kind, offsets)) in layout_fields(record, layouts)?.into_iter().enumerate()
            {
                encode_memory(&value.read(index), kind, &mut bytes[offsets], layouts)?;
            }
        }
        (Value::Array(array), Type::Array(element, bounds)) => {
            if bounds.is_empty() {
                return Err(POINTER_LAYOUT);
            }
            let (size, _) = memory_layout(element, layouts)?;
            for (indexes, field) in array.indices().zip(bytes.chunks_exact_mut(size)) {
                encode_memory(&array.get(&indexes)?, element, field, layouts)?;
            }
        }
        (_, Type::FixedString(length)) => {
            let units = value.utf16();
            if units.len() != *length {
                return Err(crate::value::MISMATCH);
            }
            for (unit, field) in units.iter().zip(bytes.as_chunks_mut::<2>().0) {
                *field = unit.to_le_bytes();
            }
        }
        _ => {
            let encoded =
                super::binary_input::encode(value, Some(kind), false, encoding_rs::WINDOWS_1252)?;
            if encoded.len() != bytes.len() {
                return Err(crate::value::MISMATCH);
            }
            bytes.copy_from_slice(&encoded);
        }
    }
    Ok(())
}

fn decode_memory(
    kind: &Type,
    mut bytes: &[u8],
    layouts: &mut Layouts,
) -> Result<Value, crate::value::Fault> {
    // limit-ok: RecordType nesting capped at depth <= 32 in syntax.rs
    Ok(match kind {
        Type::String | Type::Object | Type::Variant | Type::Class(_) => return Err(POINTER_LAYOUT),
        Type::Record(record) => {
            let Value::Record(mut value) = Value::default_for(kind) else {
                unreachable!()
            };
            for (index, (kind, offsets)) in layout_fields(record, layouts)?.into_iter().enumerate()
            {
                value.write(index, decode_memory(kind, &bytes[offsets], layouts)?);
            }
            Value::Record(value)
        }
        Type::Array(element, bounds) => {
            if bounds.is_empty() {
                return Err(POINTER_LAYOUT);
            }
            let (size, _) = memory_layout(element, layouts)?;
            let mut array = crate::VbaArray::new((**element).clone(), bounds.clone());
            for (indexes, field) in crate::array::indices(bounds).zip(bytes.chunks_exact(size)) {
                array.insert(indexes, decode_memory(element, field, layouts)?)?;
            }
            Value::Array(Box::new(array))
        }
        Type::FixedString(_) => Value::from_utf16(
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect(),
        ),
        _ => {
            super::binary_input::read_value(&mut bytes, kind, 0, false, encoding_rs::WINDOWS_1252)?
        }
    })
}

fn memory_layout(
    kind: &Type,
    records: &mut Layouts,
) -> Result<(usize, usize), crate::value::Fault> {
    // limit-ok: RecordType nesting capped at depth <= 32 in syntax.rs
    use crate::value::OVERFLOW;
    let pointer = std::mem::size_of::<usize>();
    Ok(match kind {
        Type::Byte => (1, 1),
        Type::Boolean | Type::Integer => (2, 2),
        Type::Long | Type::Single => (4, 4),
        Type::Double | Type::LongLong | Type::Currency | Type::Date => (8, pointer),
        Type::String | Type::Object | Type::Class(_) => (pointer, pointer),
        Type::Variant => (8 + 2 * pointer, pointer),
        Type::FixedString(characters) => (characters.checked_mul(2).ok_or(OVERFLOW)?, 2),
        Type::Array(_, bounds) if bounds.is_empty() => (pointer, pointer),
        Type::Array(element, bounds) => {
            let (size, alignment) = memory_layout(element, records)?;
            let count = bounds.iter().try_fold(1usize, |total, &(lower, upper)| {
                let count = usize::try_from(i64::from(upper) - i64::from(lower) + 1)
                    .map_err(|_| OVERFLOW)?;
                total.checked_mul(count).ok_or(OVERFLOW)
            })?;
            (size.checked_mul(count).ok_or(OVERFLOW)?, alignment)
        }
        Type::Record(layout) => {
            let identity = Arc::as_ptr(layout);
            if let Some(&layout) = records.get(&identity) {
                return Ok(layout);
            }
            let mut occupied = 0;
            let mut max_alignment = 1;
            for (_, field) in &layout.fields {
                let (size, alignment) = memory_layout(field, records)?;
                occupied = align(occupied, alignment)?
                    .checked_add(size)
                    .ok_or(OVERFLOW)?;
                max_alignment = max_alignment.max(alignment);
            }
            let result = (align(occupied, max_alignment)?, max_alignment);
            records.insert(identity, result);
            result
        }
    })
}
