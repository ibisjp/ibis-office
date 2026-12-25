// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Pure-Rust implementation of `System.Collections.ArrayList` (decision D3 / S2).
//!
//! Works identically across Windows, macOS, and Linux without loading `.NET CLR` (`mscoree.dll`).

use std::cmp::Ordering;

use ibis_vba::{HostError, ObjectHandle, Value, VbaArray};

const BASE: u64 = (1 << 58) | (1 << 51);
const MAX_LISTS: usize = 4096;
const MAX_ITEMS_PER_LIST: usize = 65_536;

#[derive(Default)]
pub(crate) struct ArrayLists {
    lists: Vec<Vec<Value>>,
}

impl ArrayLists {
    pub(crate) fn create(&mut self) -> Result<Value, HostError> {
        if self.lists.len() >= MAX_LISTS {
            return Err(HostError::new(28, "ArrayList object limit exceeded"));
        }
        let handle = ObjectHandle(BASE + self.lists.len() as u64);
        self.lists.push(Vec::new());
        Ok(Value::Object(handle))
    }

    pub(crate) fn contains_handle(&self, handle: ObjectHandle) -> bool {
        self.index(handle).is_some()
    }

    fn index(&self, handle: ObjectHandle) -> Option<usize> {
        let idx = usize::try_from(handle.0.checked_sub(BASE)?).ok()?;
        (idx < self.lists.len()).then_some(idx)
    }

    pub(crate) fn collection_items(&self, handle: ObjectHandle) -> Option<Vec<Value>> {
        let idx = self.index(handle)?;
        Some(self.lists[idx].clone())
    }

    pub(crate) fn member(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        let Some(idx) = self.index(handle) else {
            return Ok(None);
        };
        match name {
            "count" => {
                if !arguments.is_empty() {
                    return Err(HostError::new(450, "ArrayList.Count takes no arguments"));
                }
                Ok(Some(Value::Long(self.lists[idx].len() as i32)))
            }
            "add" => {
                let [item] = arguments else {
                    return Err(HostError::new(450, "ArrayList.Add takes one argument"));
                };
                if self.lists[idx].len() >= MAX_ITEMS_PER_LIST {
                    return Err(HostError::new(7, "ArrayList capacity limit exceeded"));
                }
                let pos = self.lists[idx].len() as i32;
                self.lists[idx].push(item.clone());
                Ok(Some(Value::Long(pos)))
            }
            "item" => {
                let [pos_val] = arguments else {
                    return Err(HostError::new(450, "ArrayList.Item takes one index"));
                };
                let pos = to_index(pos_val, self.lists[idx].len())?;
                Ok(Some(self.lists[idx][pos].clone()))
            }
            "contains" => {
                let [needle] = arguments else {
                    return Err(HostError::new(450, "ArrayList.Contains takes one argument"));
                };
                let found = self.lists[idx].iter().any(|v| vba_eq(v, needle));
                Ok(Some(Value::Boolean(found)))
            }
            "indexof" => {
                let [needle] = arguments else {
                    return Err(HostError::new(450, "ArrayList.IndexOf takes one argument"));
                };
                let pos = self.lists[idx]
                    .iter()
                    .position(|v| vba_eq(v, needle))
                    .map_or(-1, |i| i as i32);
                Ok(Some(Value::Long(pos)))
            }
            "lastindexof" => {
                let [needle] = arguments else {
                    return Err(HostError::new(450, "ArrayList.LastIndexOf takes one argument"));
                };
                let pos = self.lists[idx]
                    .iter()
                    .rposition(|v| vba_eq(v, needle))
                    .map_or(-1, |i| i as i32);
                Ok(Some(Value::Long(pos)))
            }
            "insert" => {
                let [pos_val, item] = arguments else {
                    return Err(HostError::new(450, "ArrayList.Insert takes index and value"));
                };
                if self.lists[idx].len() >= MAX_ITEMS_PER_LIST {
                    return Err(HostError::new(7, "ArrayList capacity limit exceeded"));
                }
                let pos = to_insert_index(pos_val, self.lists[idx].len())?;
                self.lists[idx].insert(pos, item.clone());
                Ok(Some(Value::Empty))
            }
            "remove" => {
                let [needle] = arguments else {
                    return Err(HostError::new(450, "ArrayList.Remove takes one argument"));
                };
                if let Some(pos) = self.lists[idx].iter().position(|v| vba_eq(v, needle)) {
                    self.lists[idx].remove(pos);
                }
                Ok(Some(Value::Empty))
            }
            "removeat" => {
                let [pos_val] = arguments else {
                    return Err(HostError::new(450, "ArrayList.RemoveAt takes one index"));
                };
                let pos = to_index(pos_val, self.lists[idx].len())?;
                self.lists[idx].remove(pos);
                Ok(Some(Value::Empty))
            }
            "clear" => {
                self.lists[idx].clear();
                Ok(Some(Value::Empty))
            }
            "sort" => {
                self.lists[idx].sort_by(vba_cmp);
                Ok(Some(Value::Empty))
            }
            "reverse" => {
                self.lists[idx].reverse();
                Ok(Some(Value::Empty))
            }
            "clone" => {
                let cloned = self.lists[idx].clone();
                if self.lists.len() >= MAX_LISTS {
                    return Err(HostError::new(28, "ArrayList object limit exceeded"));
                }
                let new_handle = ObjectHandle(BASE + self.lists.len() as u64);
                self.lists.push(cloned);
                Ok(Some(Value::Object(new_handle)))
            }
            "toarray" => {
                let items = self.lists[idx].clone();
                let upper = items.len() as i32 - 1;
                let arr = VbaArray::from_automation_values(vec![(0, upper)], items)
                    .ok_or_else(|| HostError::new(7, "Failed to allocate ArrayList.ToArray"))?;
                Ok(Some(Value::Array(Box::new(arr))))
            }
            _ => Err(HostError::new(
                438,
                format!("ArrayList does not support member '{name}'"),
            )),
        }
    }

    pub(crate) fn set_member(
        &mut self,
        handle: ObjectHandle,
        name: &str,
        arguments: &[Value],
        value: Value,
    ) -> Result<bool, HostError> {
        let Some(idx) = self.index(handle) else {
            return Ok(false);
        };
        if name == "item" {
            let [pos_val] = arguments else {
                return Err(HostError::new(450, "ArrayList.Item takes one index"));
            };
            let pos = to_index(pos_val, self.lists[idx].len())?;
            self.lists[idx][pos] = value;
            return Ok(true);
        }
        Err(HostError::new(
            438,
            format!("ArrayList does not support writable property '{name}'"),
        ))
    }

    pub(crate) fn default_member(
        &mut self,
        handle: ObjectHandle,
        arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        if self.index(handle).is_none() {
            return Ok(None);
        }
        self.member(handle, "item", arguments)
    }

    pub(crate) fn set_default_member(
        &mut self,
        handle: ObjectHandle,
        arguments: &[Value],
        value: Value,
    ) -> Result<bool, HostError> {
        if self.index(handle).is_none() {
            return Ok(false);
        }
        self.set_member(handle, "item", arguments, value)
    }
}

fn to_index(v: &Value, len: usize) -> Result<usize, HostError> {
    let i = match v {
        Value::Long(n) => *n as isize,
        Value::Integer(n) => *n as isize,
        Value::Byte(n) => *n as isize,
        Value::Double(f) => *f as isize,
        Value::Single(f) => *f as isize,
        Value::LongLong(n) => *n as isize,
        _ => return Err(HostError::new(13, "ArrayList index must be numeric")),
    };
    if i < 0 || (i as usize) >= len {
        return Err(HostError::new(9, "ArrayList index out of range"));
    }
    Ok(i as usize)
}

fn to_insert_index(v: &Value, len: usize) -> Result<usize, HostError> {
    let i = match v {
        Value::Long(n) => *n as isize,
        Value::Integer(n) => *n as isize,
        Value::Byte(n) => *n as isize,
        Value::Double(f) => *f as isize,
        Value::Single(f) => *f as isize,
        Value::LongLong(n) => *n as isize,
        _ => return Err(HostError::new(13, "ArrayList index must be numeric")),
    };
    if i < 0 || (i as usize) > len {
        return Err(HostError::new(9, "ArrayList insert index out of range"));
    }
    Ok(i as usize)
}

fn vba_as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Byte(n) => Some(f64::from(*n)),
        Value::Integer(n) => Some(f64::from(*n)),
        Value::Long(n) => Some(f64::from(*n)),
        Value::LongLong(n) => Some(*n as f64),
        Value::Single(n) => Some(f64::from(*n)),
        Value::Double(n) => Some(*n),
        Value::Currency(n) => Some(*n as f64 / 10_000.0),
        _ => None,
    }
}

fn vba_eq(a: &Value, b: &Value) -> bool {
    if let (Some(fa), Some(fb)) = (vba_as_f64(a), vba_as_f64(b)) {
        return fa == fb;
    }
    match (a, b) {
        (Value::Text(sa), Value::Text(sb)) => sa == sb,
        (Value::Boolean(ba), Value::Boolean(bb)) => ba == bb,
        (Value::Empty, Value::Empty) => true,
        _ => a.text() == b.text(),
    }
}

fn vba_cmp(a: &Value, b: &Value) -> Ordering {
    if let (Some(fa), Some(fb)) = (vba_as_f64(a), vba_as_f64(b)) {
        return fa.total_cmp(&fb);
    }
    a.text().cmp(&b.text())
}
