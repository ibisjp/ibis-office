// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{collections::BTreeMap, rc::Rc};

use crate::{
    Value,
    syntax::Type,
    value::{Fault, MAX_TEXT_BYTES},
};

pub(crate) const SUBSCRIPT: Fault = (9, "Subscript out of range");

#[derive(Clone, Debug, PartialEq)]
pub struct VbaArray {
    pub(crate) element: Type,
    pub(crate) bounds: Vec<(i32, i32)>,
    values: Rc<BTreeMap<Vec<i32>, Value>>,
}

impl VbaArray {
    /// Build a one-based, two-dimensional Variant array from row-major values.
    pub fn matrix(rows: i32, columns: i32, values: Vec<Value>) -> Option<Self> {
        if rows <= 0 || columns <= 0 || i64::from(rows) * i64::from(columns) != values.len() as i64
        {
            return None;
        }
        let mut array = Self::new(Type::Variant, vec![(1, rows), (1, columns)]);
        let indexes = (1..=rows).flat_map(|row| (1..=columns).map(move |col| vec![row, col]));
        array.values = Rc::new(indexes.zip(values).collect());
        Some(array)
    }

    /// Inclusive lower and upper bounds in VBA dimension order.
    pub fn bounds(&self) -> &[(i32, i32)] {
        &self.bounds
    }

    pub(crate) fn bound(&self, dimension: i32, upper: bool) -> Result<i32, Fault> {
        let (lower, higher) = dimension
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| self.bounds.get(index))
            .ok_or(SUBSCRIPT)?;
        Ok(if upper { *higher } else { *lower })
    }

    /// VBA VarType of a scalar element, without the vbArray flag.
    pub fn element_type_code(&self) -> i16 {
        match self.element {
            Type::Variant => 12,
            _ => Value::default_for(&self.element).type_code(),
        }
    }

    /// Read a value at the given VBA subscripts, or return None out of bounds.
    pub fn value_at(&self, indexes: &[i32]) -> Option<Value> {
        self.get(indexes).ok()
    }

    /// Build a Variant array from its inclusive bounds and values in index order,
    /// with the first dimension advancing fastest.
    pub fn from_automation_values(bounds: Vec<(i32, i32)>, values: Vec<Value>) -> Option<Self> {
        Self::from_typed_automation_values(12, bounds, values)
    }

    /// Construct an Automation array while preserving the declared scalar subtype.
    pub fn from_typed_automation_values(
        element_code: i16,
        bounds: Vec<(i32, i32)>,
        values: Vec<Value>,
    ) -> Option<Self> {
        let element = Type::from_automation_code(element_code)?;
        let count = bounds.iter().try_fold(1usize, |count, &(lo, hi)| {
            let length = usize::try_from(i64::from(hi) - i64::from(lo) + 1).ok()?;
            count.checked_mul(length)
        })?;
        if bounds.is_empty()
            || count != values.len()
            || element != Type::Variant
                && values.iter().any(|value| value.type_code() != element_code)
        {
            return None;
        }
        let mut array = Self::new(element, bounds);
        let entries = array.indices().zip(values).collect();
        array.values = Rc::new(entries);
        Some(array)
    }

    pub(crate) fn stored_entries(&self) -> impl Iterator<Item = (&Vec<i32>, &Value)> {
        self.values.iter()
    }

    pub(crate) fn new(element: Type, bounds: Vec<(i32, i32)>) -> Self {
        Self {
            element,
            bounds,
            values: Rc::default(),
        }
    }

    pub(crate) fn from_values(lower: i32, values: Vec<Value>) -> Self {
        Self::from_typed_values(Type::Variant, lower, values)
    }

    pub(crate) fn from_typed_values(element: Type, lower: i32, values: Vec<Value>) -> Self {
        let upper = lower + values.len() as i32 - 1;
        let values = values
            .into_iter()
            .enumerate()
            .map(|(offset, value)| (vec![lower + offset as i32], value))
            .collect();
        Self {
            element,
            bounds: vec![(lower, upper)],
            values: Rc::new(values),
        }
    }

    pub(crate) fn get(&self, indexes: &[i32]) -> Result<Value, Fault> {
        self.inspect_element(indexes, Value::clone)
    }

    pub(crate) fn inspect_element<R>(
        &self,
        indexes: &[i32],
        inspect: impl FnOnce(&Value) -> R,
    ) -> Result<R, Fault> {
        self.check_indexes(indexes)?;
        Ok(match self.values.get(indexes) {
            Some(value) => inspect(value),
            None => inspect(&Value::default_for(&self.element)),
        })
    }

    pub(crate) fn insert(&mut self, indexes: Vec<i32>, value: Value) -> Result<(), Fault> {
        self.check_indexes(&indexes)?;
        Rc::make_mut(&mut self.values).insert(indexes, value);
        Ok(())
    }

    pub(crate) fn to_byte_string(&self) -> Result<Vec<u8>, Fault> {
        if self.element != Type::Byte || self.bounds.len() > 1 {
            return Err((13, "Expected a one-dimensional Byte array"));
        }
        let bytes = self
            .iter()
            .take(MAX_TEXT_BYTES + 1)
            .map(|value| {
                let Value::Byte(byte) = value else {
                    unreachable!("Byte arrays contain only Byte values");
                };
                byte
            })
            .collect::<Vec<_>>();
        if bytes.len() > MAX_TEXT_BYTES {
            return Err((14, "VBA byte array exceeds the conversion limit"));
        }
        Ok(bytes)
    }

    fn check_indexes(&self, indexes: &[i32]) -> Result<(), Fault> {
        if indexes.is_empty()
            || indexes.len() != self.bounds.len()
            || indexes
                .iter()
                .zip(&self.bounds)
                .any(|(index, (lower, upper))| !(lower..=upper).contains(&index))
        {
            return Err(SUBSCRIPT);
        }
        Ok(())
    }

    pub(crate) fn resize(&mut self, bounds: Vec<(i32, i32)>, preserve: bool) -> Result<(), Fault> {
        if preserve && !self.bounds.is_empty() {
            let last = bounds.len() - 1;
            if self.bounds.len() != bounds.len()
                || self.bounds[..last] != bounds[..last]
                || self.bounds[last].0 != bounds[last].0
            {
                return Err(SUBSCRIPT);
            }
            if bounds[last].1 < self.bounds[last].1 {
                Rc::make_mut(&mut self.values).retain(|indexes, _| indexes[last] <= bounds[last].1);
            }
        } else {
            self.values = Rc::default();
        }
        self.bounds = bounds;
        Ok(())
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = Value> + '_ {
        self.indices()
            .map(|index| self.get(&index).expect("valid array index"))
    }

    pub(crate) fn into_values(self) -> impl Iterator<Item = Value> {
        enumerate_indices(self.bounds.clone())
            .map(move |index| self.get(&index).expect("valid array index"))
    }

    /// Enumerate valid subscripts, advancing the first dimension fastest.
    pub fn indices(&self) -> impl Iterator<Item = Vec<i32>> + '_ {
        // limit-ok: delegates once to free function indices(&self.bounds); not recursive
        indices(&self.bounds)
    }
}

/// Enumerate subscripts for the inclusive bounds of an array.
pub fn indices(bounds: &[(i32, i32)]) -> impl Iterator<Item = Vec<i32>> + '_ {
    // limit-ok: delegates once to free function indices(&self.bounds); not recursive
    enumerate_indices(bounds)
}

fn enumerate_indices(bounds: impl AsRef<[(i32, i32)]>) -> impl Iterator<Item = Vec<i32>> {
    let initial = bounds.as_ref();
    let mut next = (!initial.is_empty() && initial.iter().all(|(lo, hi)| lo <= hi))
        .then(|| initial.iter().map(|(lo, _)| *lo).collect::<Vec<_>>());
    std::iter::from_fn(move || {
        let mut index = next.take()?;
        let current = index.clone();
        // VBA advances the first dimension fastest.
        for (position, (lo, hi)) in bounds.as_ref().iter().enumerate() {
            if index[position] < *hi {
                index[position] += 1;
                next = Some(index);
                break;
            }
            index[position] = *lo;
        }
        Some(current)
    })
}

impl VbaArray {
    pub(crate) fn type_name(&self) -> String {
        let element = match &self.element {
            Type::Variant => "Variant",
            Type::Object => "Object",
            Type::Class(name) => name,
            Type::Record(record) => &record.name,
            Type::Byte => "Byte",
            Type::Integer => "Integer",
            Type::Long => "Long",
            Type::LongLong => "LongLong",
            Type::Single => "Single",
            Type::Double => "Double",
            Type::Currency => "Currency",
            Type::Date => "Date",
            Type::Boolean => "Boolean",
            Type::String | Type::FixedString(_) => "String",
            Type::Array(..) => unreachable!("array elements cannot have an array declaration"),
        };
        format!("{element}()")
    }

    pub(crate) fn type_code(&self) -> i16 {
        8192 | self.element_type_code()
    }
}
