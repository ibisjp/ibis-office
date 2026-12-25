// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use super::{Argument, Binary, RefCell, Run, RuntimeError, Type, Value};
use crate::{array::VbaArray, collation::TextCollator};

const MAX_DICTIONARY_ITEMS: usize = 65_536;

#[derive(Default)]
pub(super) struct Dictionary {
    pub(super) entries: Vec<(Value, Value)>,
    pub(super) comparison: i32,
}

impl Dictionary {
    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &Value> {
        self.entries.iter().map(|(key, _)| key)
    }
}

impl Run<'_> {
    fn dictionary_position(
        &mut self,
        dictionary: &Dictionary,
        key: &Value,
    ) -> Result<Option<usize>, RuntimeError> {
        if matches!(key, Value::Array(_) | Value::Record(_) | Value::Missing) {
            return Err(self.fail(5, "Invalid Dictionary key"));
        }
        self.remaining = self
            .remaining
            .checked_sub(dictionary.entries.len().div_ceil(256))
            .ok_or_else(|| self.fail(28, "VBA Dictionary search limit exceeded"))?;
        let locale = if dictionary.comparison > 2 {
            Some(
                crate::collation::lcid_collator(dictionary.comparison as u32)
                    .ok_or_else(|| self.fail(5, "Invalid Dictionary locale"))?,
            )
        } else {
            None
        };
        let collator = locale.as_ref().or_else(|| {
            (dictionary.comparison == 1
                || dictionary.comparison == -1 && self.current_module().compare_text)
                .then_some(&self.collator)
        });
        Ok(dictionary
            .entries
            .iter()
            .position(|(existing, _)| equal(existing, key, collator)))
    }

    pub(super) fn dictionary_member(
        &mut self,
        dictionary: &RefCell<Dictionary>,
        member: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        match member {
            "count" | "comparemode" | "keys" | "items" | "removeall" if arguments.is_empty() => {
                let mut dictionary = dictionary.borrow_mut();
                Ok(match member {
                    "count" => Value::Long(dictionary.entries.len() as i32),
                    "comparemode" => Value::Long(dictionary.comparison),
                    "keys" | "items" => {
                        let values = dictionary
                            .entries
                            .iter()
                            .map(|(key, value)| {
                                if member == "keys" {
                                    key.clone()
                                } else {
                                    value.clone()
                                }
                            })
                            .collect();
                        Value::Array(Box::new(VbaArray::from_values(0, values)))
                    }
                    _ => {
                        dictionary.clear();
                        drop(dictionary);
                        self.terminate_unreferenced()?;
                        Value::Empty
                    }
                })
            }
            "add" => {
                let [Some(key), Some(value)] =
                    self.bind_intrinsic_arguments(arguments, &["key", "item"])?
                else {
                    return Err(self.fail(449, "Dictionary.Add requires a key and an item"));
                };
                let mut dictionary = dictionary.borrow_mut();
                if self.dictionary_position(&dictionary, &key)?.is_some() {
                    return Err(self.fail(457, self.builtin_error_description(457)));
                }
                self.push_dictionary_entry(&mut dictionary, key, value)?;
                Ok(Value::Empty)
            }
            "item" | "exists" | "remove" => {
                let [Some(key)] = self.bind_intrinsic_arguments(arguments, &["key"])? else {
                    return Err(self.fail(449, "A Dictionary key is required"));
                };
                let mut dictionary = dictionary.borrow_mut();
                let present = self.dictionary_position(&dictionary, &key)?;
                match (member, present) {
                    ("exists", _) => Ok(Value::Boolean(present.is_some())),
                    ("item", Some(index)) => Ok(dictionary.entries[index].1.clone()),
                    ("item", None) => {
                        self.push_dictionary_entry(&mut dictionary, key, Value::Empty)?;
                        Ok(Value::Empty)
                    }
                    ("remove", Some(index)) => {
                        dictionary.entries.remove(index);
                        drop(dictionary);
                        self.terminate_unreferenced()?;
                        Ok(Value::Empty)
                    }
                    _ => Err(self.fail(32811, "Element not found")),
                }
            }
            "count" | "comparemode" | "keys" | "items" | "removeall" => {
                Err(self.fail(450, "Unexpected Dictionary arguments"))
            }
            _ => Err(self.fail(438, format!("Dictionary does not expose member {member}"))),
        }
    }

    pub(super) fn set_dictionary_member(
        &mut self,
        dictionary: &RefCell<Dictionary>,
        member: &str,
        arguments: Vec<Argument>,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if member == "comparemode" {
            if !arguments.is_empty() {
                return Err(self.fail(450, "CompareMode takes no index argument"));
            }
            let Value::Long(mode) = self.coerce(value, &Type::Long)? else {
                unreachable!()
            };
            let mut dictionary = dictionary.borrow_mut();
            if dictionary.comparison == mode {
                return Ok(());
            }
            if !dictionary.entries.is_empty()
                || !matches!(mode, -1..=1)
                    && (mode <= 2 || crate::collation::lcid_collator(mode as u32).is_none())
            {
                return Err(self.fail(5, "Invalid Dictionary comparison mode"));
            }
            dictionary.comparison = mode;
            return Ok(());
        }
        if !matches!(member, "item" | "key") {
            return Err(self.fail(
                438,
                format!("Dictionary does not expose writable member {member}"),
            ));
        }
        let [Some(key)] = self.bind_intrinsic_arguments(arguments, &["key"])? else {
            return Err(self.fail(449, "A Dictionary key is required"));
        };
        let mut dictionary = dictionary.borrow_mut();
        let present = self.dictionary_position(&dictionary, &key)?;
        if member == "key" {
            let Some(index) = present else {
                return Err(self.fail(32811, "Element not found"));
            };
            if self
                .dictionary_position(&dictionary, &value)?
                .is_some_and(|existing| existing != index)
            {
                return Err(self.fail(457, self.builtin_error_description(457)));
            }
            dictionary.entries[index].0 = value;
        } else if let Some(index) = present {
            dictionary.entries[index].1 = value;
        } else {
            self.push_dictionary_entry(&mut dictionary, key, value)?;
        }
        drop(dictionary);
        self.terminate_unreferenced()
    }

    fn push_dictionary_entry(
        &self,
        dictionary: &mut Dictionary,
        key: Value,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if dictionary.entries.len() >= MAX_DICTIONARY_ITEMS {
            return Err(self.fail(28, "VBA Dictionary item limit exceeded"));
        }
        dictionary.entries.push((key, value));
        Ok(())
    }
}

fn equal(left: &Value, right: &Value, collator: Option<&TextCollator>) -> bool {
    if left.is_string() && right.is_string() {
        return match (left, right, collator) {
            (Value::Text(left), Value::Text(right), Some(collator)) => {
                collator.compare(left, right).is_eq()
            }
            _ => left.string_bytes() == right.string_bytes(),
        };
    }
    // Automation compares Boolean and Date keys by their numeric values.
    // Keep the original variants in entries so Keys retains their subtypes.
    let numeric = |value: &Value| {
        matches!(
            value,
            Value::Empty
                | Value::Date(_)
                | Value::Boolean(_)
                | Value::Byte(_)
                | Value::Integer(_)
                | Value::Long(_)
                | Value::LongLong(_)
                | Value::Single(_)
                | Value::Double(_)
                | Value::Currency(_)
                | Value::Decimal(_)
        )
    };
    if numeric(left) && numeric(right) {
        return left
            .clone()
            .binary_with_variant(Binary::Equal, right.clone(), [true, true], None)
            .ok()
            == Some(Value::Boolean(true));
    }
    left == right
}
