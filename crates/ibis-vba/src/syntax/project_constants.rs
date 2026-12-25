// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use super::{ConstantValue, RecordType, Token, TokenKind, Type, Value, parser_with_bindings};
use crate::tokenize;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::Arc,
};

/// A module that can export declarations to its project at compile time.
pub struct ConstantModule<'a> {
    pub name: &'a str,
    pub source: &'a str,
    pub exports_constants: bool,
    pub compiler_constants: &'a [(String, i16)],
}

#[derive(Clone, Default)]
pub struct ProjectConstants {
    values: Rc<BTreeMap<String, ConstantValue>>,
    declarations: Rc<BTreeMap<String, usize>>,
    library_lookup: Option<fn(&str) -> Option<Value>>,
    library_longs: Option<Arc<BTreeMap<String, i32>>>,
    library_enums: Option<Arc<BTreeSet<String>>>,
    records: Rc<BTreeMap<String, BTreeMap<String, Arc<RecordType>>>>,
    record_exports: Rc<BTreeMap<String, BTreeSet<String>>>,
    module: Option<String>,
}

impl ProjectConstants {
    /// Bind compile-time declarations in the named module's scope.
    pub fn in_module(&self, module: &str) -> Self {
        Self { module: Some(module.to_lowercase()), ..self.clone() }
    }

    pub(super) fn own_record(&self, name: &str) -> Option<Arc<RecordType>> {
        self.records.get(self.module.as_ref()?)?.get(name).cloned()
    }

    pub(super) fn lookup_record(&self, name: &str) -> Result<Option<Arc<RecordType>>, &'static str> {
        if let Some((module, local)) = name.split_once('.') {
            return Ok(self.records.get(module).filter(|_| {
                self.module.as_deref() == Some(module)
                    || self.record_exports.get(local).is_some_and(|modules| modules.contains(module))
            }).and_then(|records| records.get(local)).cloned());
        }
        if let Some(record) = self.own_record(name) {
            return Ok(Some(record));
        }
        let Some(modules) = self.record_exports.get(name) else { return Ok(None) };
        if modules.len() > 1 { return Err("Ambiguous VBA project type"); }
        Ok(modules.first().and_then(|module| self.records.get(module)?.get(name)).cloned())
    }

    /// Provide the host's constant metadata during compilation without invoking VBA or COM.
    pub fn with_library_lookup(mut self, lookup: fn(&str) -> Option<Value>) -> Self {
        self.library_lookup = Some(lookup);
        self
    }

    /// Use normalized Long constants copied from external library metadata.
    pub fn with_library_longs(mut self, values: Arc<BTreeMap<String, i32>>) -> Self {
        self.library_longs = Some(values);
        self
    }

    /// Use normalized type names from the host's reviewed library enum metadata.
    pub fn with_library_enums(mut self, enums: Arc<BTreeSet<String>>) -> Self {
        self.library_enums = Some(enums);
        self
    }

    pub(super) fn is_library_enum(&self, name: &str) -> bool {
        self.library_enums
            .as_deref()
            .is_some_and(|enums| enums.contains(name))
    }

    pub(super) fn lookup(&self, name: &str) -> Result<Option<ConstantValue>, &'static str> {
        // limit-ok: invokes closure parameter lookup(name); not recursive
        match self.declarations.get(name) {
            Some(1) => self
                .values
                .get(name)
                .cloned()
                .map(Some)
                .ok_or("Unresolved VBA project constant"),
            Some(_) => Err("Ambiguous VBA project constant"),
            None => Ok(self.values.get(name).cloned().or_else(|| {
                self.library_lookup
                    .and_then(|lookup| lookup(name))
                    .or_else(|| {
                        self.library_longs
                            .as_deref()?
                            .get(name)
                            .copied()
                            .map(Value::Long)
                    })
                    .map(ConstantValue::from_value)
            })),
        }
    }

    /// Resolve public declarations in dependency order. Failed declarations stay
    /// unresolved and are diagnosed when their owning module is compiled.
    pub fn from_modules(modules: &[ConstantModule<'_>], public_enums: &[String]) -> Self {
        Self::default().resolve_modules(modules, public_enums)
    }

    pub fn resolve_modules(
        mut self,
        modules: &[ConstantModule<'_>],
        public_enums: &[String],
    ) -> Self {
        let mut counts = BTreeMap::new();
        let mut pending = Vec::new();
        for module in modules {
            let source = module.source.as_bytes();
            let has_enum = source
                .windows(4)
                .any(|word| word.eq_ignore_ascii_case(b"enum"));
            let has_exported_constant = module.exports_constants
                && source
                    .windows(5)
                    .any(|word| word.eq_ignore_ascii_case(b"const"));
            let has_records = source.windows(4).any(|word| word.eq_ignore_ascii_case(b"type"));
            if !(has_enum || has_exported_constant || has_records) {
                continue;
            }
            let Ok(tokens) = tokenize(module.source).and_then(|tokens| {
                crate::conditional::preprocess(tokens, module.compiler_constants)
            }) else {
                continue;
            };
            let name = module.name.to_lowercase();
            let names = public_headers(&tokens, &name, module.exports_constants);
            if names.is_empty() && !has_records {
                continue;
            }
            for name in names {
                *counts.entry(name).or_insert(0usize) += 1;
            }
            pending.push((name, module.exports_constants, tokens));
        }
        // Names shadow library members even while their declarations are unresolved.
        self.declarations = Rc::new(counts);
        while !pending.is_empty() {
            let before = pending.len();
            let mut exports = Vec::new();
            let mut records = Vec::new();
            pending.retain(|(name, exports_constants, tokens)| {
                let Ok(module) =
                    parser_with_bindings(tokens.clone(), public_enums, &self.in_module(name)).module(true)
                else {
                    return true;
                };
                if *exports_constants {
                    exports.extend(module.code.declarations.iter().filter_map(|declaration| {
                        let value = declaration
                            .constant
                            .as_ref()
                            .filter(|_| declaration.public)?;
                        Some((
                            name.clone(),
                            declaration.name.clone(),
                            ConstantValue {
                                kind: declaration.kind.clone(),
                                value: value.clone(),
                            },
                        ))
                    }));
                }
                for enumeration in &module.code.public_enums {
                    if let Some(members) = module.code.enums.get(enumeration) {
                        exports.extend(members.iter().map(|(member, value)| {
                            (
                                enumeration.clone(),
                                member.clone(),
                                ConstantValue::from_value(value.clone()),
                            )
                        }));
                    }
                }
                if !module.code.records.is_empty() {
                    records.push((name.clone(), module.code.records.clone(), if *exports_constants { module.code.public_records.clone() } else { BTreeSet::new() }));
                }
                false
            });
            if pending.len() == before {
                break;
            }
            let values = Rc::make_mut(&mut self.values);
            for (qualifier, name, value) in exports {
                let qualified = format!("{qualifier}.{name}");
                if self.declarations.get(&qualified) == Some(&1) {
                    values.insert(qualified, value.clone());
                }
                if self.declarations.get(&name) == Some(&1) {
                    values.insert(name, value);
                }
            }
            for (module, layouts, exported) in records {
                Rc::make_mut(&mut self.records).insert(module.clone(), layouts);
                let catalog = Rc::make_mut(&mut self.record_exports);
                for name in exported { catalog.entry(name).or_default().insert(module.clone()); }
            }
        }
        self
    }
}

fn public_headers(tokens: &[Token<'_>], module: &str, exports_constants: bool) -> Vec<String> {
    let mut names = Vec::new();
    let mut enumeration: Option<(String, bool)> = None;
    for statement in tokens.split(|token| {
        matches!(
            token.kind,
            TokenKind::EndLine | TokenKind::Punctuation(':') | TokenKind::EndFile
        )
    }) {
        let mut words = statement.iter().map(|token| &token.kind);
        let Some(TokenKind::Word(keyword)) = words.next() else {
            continue;
        };
        if let Some((name, public)) = &enumeration {
            if keyword.eq_ignore_ascii_case("end") {
                enumeration = None;
            } else if *public {
                let member = keyword.to_lowercase();
                names.push(format!("{name}.{member}"));
                names.push(member);
            }
            continue;
        }
        let public =
            keyword.eq_ignore_ascii_case("public") || keyword.eq_ignore_ascii_case("global");
        let scoped = public || keyword.eq_ignore_ascii_case("private");
        let mut keyword = *keyword;
        if scoped {
            let Some(TokenKind::Word(next)) = words.next() else {
                continue;
            };
            keyword = next;
        }
        if keyword.eq_ignore_ascii_case("static") {
            let Some(TokenKind::Word(next)) = words.next() else {
                continue;
            };
            keyword = next;
        }
        if ["sub", "function", "property"]
            .iter()
            .any(|word| keyword.eq_ignore_ascii_case(word))
        {
            break;
        }
        if keyword.eq_ignore_ascii_case("enum") {
            if let Some(TokenKind::Word(name)) = words.next() {
                enumeration = Some((name.to_lowercase(), !scoped || public));
            }
            continue;
        }
        if !exports_constants || !public || !keyword.eq_ignore_ascii_case("const") {
            continue;
        }
        let mut expect_name = true;
        let mut depth = 0u32;
        for token in words {
            match token {
                TokenKind::Word(name) if expect_name => {
                    let name = Type::identifier_suffix(name).0.to_lowercase();
                    names.push(format!("{module}.{name}"));
                    names.push(name);
                    expect_name = false;
                }
                TokenKind::Punctuation('(') => depth += 1,
                TokenKind::Punctuation(')') => depth = depth.saturating_sub(1),
                TokenKind::Punctuation(',') if depth == 0 => expect_name = true,
                _ => {}
            }
        }
    }
    names
}
