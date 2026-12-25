// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

use fancy_regex::{Captures, Regex, RegexBuilder};

use super::{Argument, BuiltinObject, ClassInstance, ClassObject, Run, RuntimeError, Type, Value};
use crate::value::MAX_TEXT_BYTES;

const MAX_PATTERN_BYTES: usize = 16 * 1024;
const MAX_MATCHES: usize = 32_768;
const SURROGATES: u32 = 0xF0000;

pub(super) enum Object {
    RegExp(RefCell<Settings>),
    Matches(Vec<Rc<MatchData>>),
    Match(Rc<MatchData>),
    SubMatches(Rc<MatchData>),
}

#[derive(Default)]
pub(super) struct Settings {
    pattern: String,
    global: bool,
    ignore_case: bool,
    multiline: bool,
    compiled: Option<Rc<Regex>>,
}

pub(super) struct MatchData {
    first: i32,
    length: i32,
    value: String,
    groups: Vec<Option<String>>,
    object: RefCell<Weak<ClassInstance>>,
    submatches: RefCell<Weak<ClassInstance>>,
}

// Preserve shared Match/SubMatches identity without transferring thread-local
// weak references or the compiled regex cache to another interpreter.
pub(super) struct SavedMatch {
    first: i32,
    length: i32,
    value: String,
    groups: Vec<Option<String>>,
}

impl SavedMatch {
    pub(super) fn restore(self) -> Rc<MatchData> {
        Rc::new(MatchData {
            first: self.first,
            length: self.length,
            value: self.value,
            groups: self.groups,
            object: RefCell::default(),
            submatches: RefCell::default(),
        })
    }
}

pub(super) enum Snapshot {
    Settings(String, bool, bool, bool),
    Matches(Vec<usize>),
    Match(usize),
    SubMatches(usize),
}

impl Snapshot {
    pub(super) fn restore(self, data: &[Rc<MatchData>]) -> Object {
        match self {
            Self::Settings(pattern, global, ignore_case, multiline) => {
                Object::RegExp(RefCell::new(Settings {
                    pattern,
                    global,
                    ignore_case,
                    multiline,
                    compiled: None,
                }))
            }
            Self::Matches(ids) => {
                Object::Matches(ids.into_iter().map(|i| data[i].clone()).collect())
            }
            Self::Match(id) => Object::Match(data[id].clone()),
            Self::SubMatches(id) => Object::SubMatches(data[id].clone()),
        }
    }
}

impl Object {
    pub(super) fn reconnect(&self, instance: &Rc<ClassInstance>) {
        match self {
            Self::Match(data) => *data.object.borrow_mut() = Rc::downgrade(instance),
            Self::SubMatches(data) => *data.submatches.borrow_mut() = Rc::downgrade(instance),
            _ => {}
        }
    }

    pub(super) fn snapshot(
        &self,
        ids: &mut std::collections::BTreeMap<*const MatchData, usize>,
        data: &mut Vec<SavedMatch>,
        budget: &mut usize,
    ) -> Option<Snapshot> {
        let mut save = |item: &Rc<MatchData>| {
            let key = Rc::as_ptr(item);
            if let Some(&id) = ids.get(&key) {
                return Some(id);
            }
            *budget = budget.checked_sub(1 + item.groups.len() + item.value.len().div_ceil(128))?;
            for text in item.groups.iter().flatten() {
                *budget = budget.checked_sub(text.len().div_ceil(128))?;
            }
            let id = data.len();
            data.push(SavedMatch {
                first: item.first,
                length: item.length,
                value: item.value.clone(),
                groups: item.groups.clone(),
            });
            ids.insert(key, id);
            Some(id)
        };
        Some(match self {
            Self::RegExp(settings) => {
                let settings = settings.try_borrow().ok()?;
                *budget = budget.checked_sub(1 + settings.pattern.len().div_ceil(128))?;
                Snapshot::Settings(
                    settings.pattern.clone(),
                    settings.global,
                    settings.ignore_case,
                    settings.multiline,
                )
            }
            Self::Matches(items) => {
                Snapshot::Matches(items.iter().map(save).collect::<Option<_>>()?)
            }
            Self::Match(item) => Snapshot::Match(save(item)?),
            Self::SubMatches(item) => Snapshot::SubMatches(save(item)?),
        })
    }

    pub(super) fn regexp() -> Self {
        Self::RegExp(RefCell::default())
    }

    fn type_name(&self) -> (&'static str, &'static str) {
        match self {
            Self::RegExp(_) => ("vbscript.regexp", "RegExp"),
            Self::Matches(_) => ("vbscript.matchcollection", "MatchCollection"),
            Self::Match(_) => ("vbscript.match", "Match"),
            Self::SubMatches(_) => ("vbscript.submatches", "SubMatches"),
        }
    }

    pub(super) fn supports_type(&self, name: &str) -> bool {
        self.type_name().1.eq_ignore_ascii_case(name)
    }
}

impl Run<'_> {
    pub(super) fn new_regexp_object(&mut self, object: Object) -> Result<Value, RuntimeError> {
        let (class, name) = object.type_name();
        self.initialize_instance(
            class,
            Rc::from(name),
            Self::builtin_instance_module(),
            Some(BuiltinObject::RegExp(object)),
        )
    }

    pub(super) fn regexp_member(
        &mut self,
        object: &Object,
        member: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        match object {
            Object::RegExp(settings) => self.regexp_operation(settings, member, arguments),
            Object::Matches(matches) => match member {
                "count" if arguments.is_empty() => Ok(Value::Long(matches.len() as i32)),
                "item" => {
                    let index = self.regexp_collection_index(arguments, matches.len())?;
                    self.regexp_match_object(&matches[index], false)
                }
                _ => Err(self.fail(438, "Unsupported MatchCollection member")),
            },
            Object::Match(item) if member == "submatches" && !arguments.is_empty() => {
                let index = self.regexp_collection_index(arguments, item.groups.len())?;
                Ok(item.groups[index].as_deref().map_or(Value::Empty, decode))
            }
            Object::Match(item) if arguments.is_empty() => Ok(match member {
                "firstindex" => Value::Long(item.first),
                "length" => Value::Long(item.length),
                "value" => decode(&item.value),
                "submatches" => self.regexp_match_object(item, true)?,
                _ => return Err(self.fail(438, "Unsupported Match member")),
            }),
            Object::SubMatches(item) => match member {
                "count" if arguments.is_empty() => Ok(Value::Long(item.groups.len() as i32)),
                "item" => {
                    let index = self.regexp_collection_index(arguments, item.groups.len())?;
                    Ok(item.groups[index].as_deref().map_or(Value::Empty, decode))
                }
                _ => Err(self.fail(438, "Unsupported SubMatches member")),
            },
            Object::Match(_) => Err(self.fail(450, "Match properties take no arguments")),
        }
    }

    pub(super) fn regexp_default(
        &mut self,
        object: &Object,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let member = if matches!(object, Object::Match(_)) {
            "value"
        } else {
            "item"
        };
        self.regexp_member(object, member, arguments)
    }

    pub(super) fn regexp_items(&mut self, object: &Object) -> Result<Vec<Value>, RuntimeError> {
        match object {
            Object::Matches(matches) => matches
                .iter()
                .map(|item| self.regexp_match_object(item, false))
                .collect(),
            Object::SubMatches(item) => Ok(item
                .groups
                .iter()
                .map(|value| value.as_deref().map_or(Value::Empty, decode))
                .collect()),
            _ => Err(self.fail(438, "The regular expression object is not enumerable")),
        }
    }

    pub(super) fn set_regexp_member(
        &mut self,
        object: &Object,
        member: &str,
        args: Vec<Argument>,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if !args.is_empty() {
            return Err(self.fail(450, "RegExp settings take no index argument"));
        }
        let Object::RegExp(settings) = object else {
            return Err(self.fail(438, "Regular expression results are read-only"));
        };
        match member {
            "pattern" => {
                let pattern = self.regexp_text(value)?;
                if pattern.len() > MAX_PATTERN_BYTES {
                    return Err(self.fail(7, "Regular expression pattern exceeds the size limit"));
                }
                let mut settings = settings.borrow_mut();
                settings.pattern = pattern;
                settings.compiled = None;
            }
            "global" | "ignorecase" | "multiline" => {
                let value = self.scalar(value)?;
                let value = self
                    .regional
                    .boolean(value)
                    .map_err(|error| self.fault(error))?;
                let mut settings = settings.borrow_mut();
                match member {
                    "global" => settings.global = value,
                    "ignorecase" => {
                        settings.ignore_case = value;
                        settings.compiled = None;
                    }
                    _ => {
                        settings.multiline = value;
                        settings.compiled = None;
                    }
                }
            }
            _ => return Err(self.fail(438, format!("Unsupported RegExp property {member}"))),
        }
        Ok(())
    }

    fn regexp_operation(
        &mut self,
        settings: &RefCell<Settings>,
        member: &str,
        args: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let (text, replacement) = match member {
            "pattern" | "global" | "ignorecase" | "multiline" if args.is_empty() => {
                let settings = settings.borrow();
                return Ok(match member {
                    "pattern" => decode(&settings.pattern),
                    "global" => Value::Boolean(settings.global),
                    "ignorecase" => Value::Boolean(settings.ignore_case),
                    _ => Value::Boolean(settings.multiline),
                });
            }
            "execute" | "test" => {
                let [Some(text)] = self.bind_intrinsic_arguments(args, &["sourcestring"])? else {
                    return Err(self.fail(449, "RegExp requires a source string"));
                };
                (self.regexp_text(text)?, None)
            }
            "replace" => {
                let [Some(text), Some(replacement)] =
                    self.bind_intrinsic_arguments(args, &["sourcestring", "replacevar"])?
                else {
                    return Err(self.fail(
                        449,
                        "RegExp.Replace requires source and replacement strings",
                    ));
                };
                (
                    self.regexp_text(text)?,
                    Some(self.regexp_text(replacement)?),
                )
            }
            "pattern" | "global" | "ignorecase" | "multiline" => {
                return Err(self.fail(450, "RegExp settings take no arguments"));
            }
            _ => return Err(self.fail(438, format!("Unsupported RegExp member {member}"))),
        };
        let (regex, global) = {
            let mut settings = settings.borrow_mut();
            if settings.compiled.is_none() {
                validate_pattern(&settings.pattern).map_err(|message| self.fail(5017, message))?;
                let pattern = translate_escapes(&settings.pattern);
                let regex = RegexBuilder::new(&pattern)
                    .case_insensitive(settings.ignore_case)
                    .multi_line(settings.multiline)
                    .backtrack_limit(150_000)
                    .delegate_size_limit(1_048_576)
                    .build()
                    .map_err(|error| {
                        self.fail(5017, format!("Regular expression syntax: {error}"))
                    })?;
                settings.compiled = Some(Rc::new(regex));
            }
            (
                Rc::clone(settings.compiled.as_ref().expect("compiled pattern")),
                settings.global,
            )
        };
        let fault = |run: &Self, error| {
            run.fail(7, format!("Regular expression evaluation failed: {error}"))
        };
        if member == "test" {
            return regex
                .is_match(text.as_str())
                .map(Value::Boolean)
                .map_err(|error| fault(self, error));
        }
        let mut matches = Vec::new();
        let mut output = String::new();
        let (mut bytes, mut first, mut prior, mut last_start) = (0usize, 0usize, 0usize, 0usize);
        let count = if global { MAX_MATCHES + 1 } else { 1 };
        for (index, captures) in regex.captures_iter(text.as_str()).take(count).enumerate() {
            self.remaining = self
                .remaining
                .checked_sub(1)
                .ok_or_else(|| self.fail(28, "Regular expression match limit exceeded"))?;
            if index == MAX_MATCHES {
                return Err(self.fail(7, "Too many regular expression matches"));
            }
            let captures = captures.map_err(|error| fault(self, error))?;
            let found = captures
                .get(0)
                .expect("regular expression has a full match");
            if let Some(replacement) = &replacement {
                append(&mut output, &text[prior..found.start()])
                    .map_err(|()| self.fail(14, "Regular expression output is too large"))?;
                append_substitution(&mut output, replacement, &text, &captures)
                    .map_err(|()| self.fail(14, "Regular expression output is too large"))?;
                prior = found.end();
            } else {
                first += text[last_start..found.start()].chars().count();
                last_start = found.start();
                let mut groups = Vec::new();
                for group in (1..captures.len()).map(|number| captures.get(number)) {
                    bytes = bytes
                        .checked_add(group.map_or(1, |value| value.as_str().len().max(1)))
                        .filter(|&bytes| bytes <= MAX_TEXT_BYTES)
                        .ok_or_else(|| {
                            self.fail(7, "Regular expression captures exceed the size limit")
                        })?;
                    groups.push(group.map(|value| value.as_str().to_string()));
                }
                bytes = bytes.saturating_add(found.as_str().len().max(1));
                if bytes > MAX_TEXT_BYTES {
                    return Err(self.fail(7, "Regular expression captures exceed the size limit"));
                }
                matches.push(Rc::new(MatchData {
                    first: first as i32,
                    length: found.as_str().chars().count() as i32,
                    value: found.as_str().to_string(),
                    groups,
                    object: RefCell::default(),
                    submatches: RefCell::default(),
                }));
            }
        }
        if replacement.is_some() {
            append(&mut output, &text[prior..])
                .map_err(|()| self.fail(14, "Regular expression output is too large"))?;
            Ok(decode(&output))
        } else {
            self.new_regexp_object(Object::Matches(matches))
        }
    }

    fn regexp_collection_index(
        &mut self,
        arguments: Vec<Argument>,
        count: usize,
    ) -> Result<usize, RuntimeError> {
        let [Some(index)] = self.bind_intrinsic_arguments(arguments, &["index"])? else {
            return Err(self.fail(449, "A regular expression match index is required"));
        };
        let index = self.scalar(index)?;
        let Value::Long(index) = self.coerce(index, &Type::Long)? else {
            unreachable!()
        };
        usize::try_from(index)
            .ok()
            .filter(|&index| index < count)
            .ok_or_else(|| self.fail(9, "Regular expression match index is out of range"))
    }

    fn regexp_text(&mut self, value: Value) -> Result<String, RuntimeError> {
        let value = self.string_value(value)?;
        if value.string_byte_len() % 2 != 0 {
            return Err(self.fail(5, "Regular expressions require complete UTF-16 code units"));
        }
        Ok(value.utf16().iter().copied().map(encode_unit).collect())
    }

    fn regexp_match_object(
        &mut self,
        item: &Rc<MatchData>,
        groups: bool,
    ) -> Result<Value, RuntimeError> {
        let cache = if groups {
            &item.submatches
        } else {
            &item.object
        };
        if let Some(instance) = cache.borrow().upgrade() {
            return Ok(Value::Instance(ClassObject(instance, None)));
        }
        let object = if groups {
            Object::SubMatches(Rc::clone(item))
        } else {
            Object::Match(Rc::clone(item))
        };
        let value = self.new_regexp_object(object)?;
        if let Value::Instance(instance) = &value {
            *cache.borrow_mut() = Rc::downgrade(&instance.0);
        }
        Ok(value)
    }
}

// RegExp works on BSTR code units. Give each surrogate an otherwise unused scalar
// so the Rust engine can match and return individual units without replacing them.
fn encode_unit(unit: u16) -> char {
    let codepoint = if (0xd800..=0xdfff).contains(&unit) {
        SURROGATES + u32::from(unit - 0xd800)
    } else {
        u32::from(unit)
    };
    char::from_u32(codepoint).expect("mapped VBA code unit")
}

fn decode(text: &str) -> Value {
    Value::from_utf16(
        text.chars()
            .map(|ch| {
                let unit = u32::from(ch);
                if unit >= SURROGATES {
                    (unit - SURROGATES + 0xd800) as u16
                } else {
                    unit as u16
                }
            })
            .collect(),
    )
}

fn translate_escapes(pattern: &str) -> String {
    // limit-ok: pattern bounded by MAX_PATTERN_BYTES (16 KiB)
    use std::fmt::Write as _;

    let mut result = String::with_capacity(pattern.len());
    let mut characters = pattern.chars();
    let mut in_class = false;
    while let Some(ch) = characters.next() {
        if ch != '\\' {
            match ch {
                '[' => in_class = true,
                ']' => in_class = false,
                _ => {}
            }
            result.push(ch);
            continue;
        }
        let next = characters.next();
        // VBScript uses ASCII word and digit classes even for BSTR input.
        // Keep escaped backslashes literal and never add capturing groups.
        let expansion = match next {
            Some('d') => Some("[0-9]"),
            Some('D') => Some("[^0-9]"),
            Some('w') => Some("[A-Za-z0-9_]"),
            Some('W') => Some("[^A-Za-z0-9_]"),
            Some('b') if in_class => Some(r"\x08"),
            Some('b') => {
                Some(r"(?:(?<=[A-Za-z0-9_])(?![A-Za-z0-9_])|(?<![A-Za-z0-9_])(?=[A-Za-z0-9_]))")
            }
            Some('B') if !in_class => {
                Some(r"(?:(?<=[A-Za-z0-9_])(?=[A-Za-z0-9_])|(?<![A-Za-z0-9_])(?![A-Za-z0-9_]))")
            }
            _ => None,
        };
        if let Some(expansion) = expansion {
            result.push_str(expansion);
            continue;
        }
        if next == Some('c') {
            if let Some(letter) = characters.clone().next().filter(char::is_ascii_alphabetic) {
                characters.next();
                write!(result, "\\x{:02x}", letter as u8 & 31).expect("writing to String");
            } else {
                result.push('c');
            }
            continue;
        }
        if next == Some('u')
            && let Some(digits) = characters.as_str().get(..4)
            && let Ok(unit) = u16::from_str_radix(digits, 16)
        {
            write!(result, "\\x{{{:x}}}", u32::from(encode_unit(unit))).expect("writing to String");
            characters = characters.as_str()[4..].chars();
        } else {
            result.push('\\');
            result.extend(next);
        }
    }
    result
}

fn validate_pattern(pattern: &str) -> Result<(), &'static str> {
    let mut escaped = false;
    let mut character_class = false;
    let mut characters = pattern.chars().peekable();
    while let Some(ch) = characters.next() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '[' if !character_class => character_class = true,
            ']' if character_class => character_class = false,
            '(' if !character_class
                && characters.next_if_eq(&'?').is_some()
                && !matches!(characters.next(), Some(':' | '=' | '!')) =>
            {
                return Err("Unsupported VBScript regular expression group");
            }
            _ => {}
        }
    }
    Ok(())
}

fn append(output: &mut String, value: &str) -> Result<(), ()> {
    if value.len() > MAX_TEXT_BYTES.saturating_sub(output.len()) {
        return Err(());
    }
    output.push_str(value);
    Ok(())
}

fn append_substitution(
    output: &mut String,
    template: &str,
    text: &str,
    captures: &Captures<'_, str>,
) -> Result<(), ()> {
    let found = captures.get(0).expect("full match");
    let mut rest = template;
    while let Some((literal, suffix)) = rest.split_once('$') {
        append(output, literal)?;
        let token = suffix.as_bytes().first().copied();
        let value = match token {
            Some(b'$') => Some("$"),
            Some(b'&') => Some(found.as_str()),
            Some(b'`') => Some(&text[..found.start()]),
            Some(b'\'') => Some(&text[found.end()..]),
            Some(digit @ b'1'..=b'9') if usize::from(digit - b'0') < captures.len() => Some(
                captures
                    .get(usize::from(digit - b'0'))
                    .map_or("", |value| value.as_str()),
            ),
            _ => None,
        };
        if let Some(value) = value {
            append(output, value)?;
            rest = &suffix[1..];
        } else {
            append(output, "$")?;
            rest = suffix;
        }
    }
    append(output, rest)
}
