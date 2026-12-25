// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Module preprocessing for MS-VBAL section 3.4.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    SourceError, Token, TokenKind, Value,
    collation::{TextCollator, system_collator, system_locale},
    regional::Regional,
    syntax::{Binary, Expression, Type, standalone_expression},
    value::{Fault, literal},
};

const MAX_DEPTH: usize = 64;
const MAX_CONSTANT_STRING: usize = 1024 * 1024;
const INVALID: Fault = (5, "Invalid conditional compilation expression");

#[derive(Default)]
struct Branch {
    parent_included: bool,
    included: bool,
    matched: bool,
    else_seen: bool,
}

fn compiler_constant(name: &str) -> Option<Value> {
    let value = match name {
        "vba7" | "vba6" => true,
        "win16" => false,
        "mac" => cfg!(target_os = "macos"),
        "win32" => cfg!(windows),
        "win64" => cfg!(all(windows, target_pointer_width = "64")),
        _ => return None,
    };
    Some(Value::Boolean(value))
}

fn word<'a>(token: Option<&Token<'a>>) -> Option<&'a str> {
    match token?.kind {
        TokenKind::Word(name) => Some(name),
        _ => None,
    }
}

fn error(token: &Token<'_>, message: impl Into<String>) -> SourceError {
    SourceError {
        range: token.range,
        message: message.into(),
    }
}

pub(crate) fn preprocess<'a>(
    tokens: Vec<Token<'a>>,
    project_constants: &[(String, i16)],
) -> Result<Vec<Token<'a>>, SourceError> {
    if !tokens
        .iter()
        .any(|token| token.kind == TokenKind::Punctuation('#'))
    {
        return Ok(tokens);
    }
    let mut constants: BTreeMap<_, _> = project_constants
        .iter()
        .map(|(name, value)| (name.to_lowercase(), Value::Integer(*value)))
        .collect();
    let locale = system_locale(None);
    let regional = Regional::from_system_locale(locale.as_ref());
    let collator = system_collator(locale);
    let mut module_constants = BTreeSet::new();
    let mut branches: Vec<Branch> = Vec::new();
    let mut output = Vec::new();
    let mut lines = tokens
        .split_inclusive(|token| matches!(token.kind, TokenKind::EndLine | TokenKind::EndFile));
    for line in &mut lines {
        let (end, content) = line.split_last().expect("non-empty logical line");
        let included = branches.last().is_none_or(|branch| branch.included);
        let Some(hash) = content
            .first()
            .filter(|token| token.kind == TokenKind::Punctuation('#'))
        else {
            if included {
                output.extend_from_slice(content);
            }
            output.push(end.clone());
            continue;
        };
        let name = word(content.get(1))
            .unwrap_or_default()
            .to_ascii_lowercase();
        let args = content.get(2..).unwrap_or_default();
        match name.as_str() {
            "const" => {
                let binding = word(args.first())
                    .ok_or_else(|| error(hash, "Expected a conditional constant name"))?;
                let binding = binding
                    .trim_end_matches(['%', '&', '!', '#', '@', '$', '^'])
                    .to_lowercase();
                if !args
                    .get(1)
                    .is_some_and(|token| token.kind == TokenKind::Operator("="))
                {
                    return Err(error(hash, "Expected = in #Const"));
                }
                if compiler_constant(&binding).is_some()
                    || !module_constants.insert(binding.clone())
                {
                    return Err(error(
                        hash,
                        format!("Duplicate or reserved conditional constant {binding}"),
                    ));
                }
                // MS-VBAL defines module constants even in excluded blocks.
                let value =
                    directive_value(&args[2..], end, hash, &constants, &collator, &regional)?;
                constants.insert(binding, value);
            }
            "if" => {
                if branches.len() == MAX_DEPTH {
                    return Err(error(
                        hash,
                        "Too many nested conditional compilation blocks",
                    ));
                }
                let matched =
                    directive_condition(args, end, hash, &constants, &collator, &regional)?;
                branches.push(Branch {
                    parent_included: included,
                    included: included && matched,
                    matched,
                    else_seen: false,
                });
            }
            "elseif" | "else" => {
                let branch = branches
                    .last_mut()
                    .ok_or_else(|| error(hash, "Conditional branch has no matching #If"))?;
                if branch.else_seen {
                    return Err(error(hash, "A conditional branch cannot follow #Else"));
                }
                let matches = if name == "elseif" {
                    directive_condition(args, end, hash, &constants, &collator, &regional)?
                } else {
                    if !args.is_empty() {
                        return Err(error(hash, "Unexpected text after #Else"));
                    }
                    branch.else_seen = true;
                    true
                };
                branch.included = branch.parent_included && !branch.matched && matches;
                branch.matched |= matches;
            }
            "endif" | "end" => {
                let valid = if name == "end" {
                    args.len() == 1
                        && word(args.first()).is_some_and(|name| name.eq_ignore_ascii_case("if"))
                } else {
                    args.is_empty()
                };
                if !valid {
                    return Err(error(hash, "Expected #End If or #EndIf"));
                }
                branches
                    .pop()
                    .ok_or_else(|| error(hash, "#End If has no matching #If"))?;
            }
            _ => return Err(error(hash, "Unknown conditional compilation directive")),
        }
        output.push(end.clone());
    }
    if !branches.is_empty() {
        return Err(error(tokens.last().unwrap(), "Missing #End If"));
    }
    Ok(output)
}

fn directive_value<'a>(
    tokens: &[Token<'a>],
    end: &Token<'a>,
    directive: &Token<'a>,
    constants: &BTreeMap<String, Value>,
    collator: &TextCollator,
    regional: &Regional,
) -> Result<Value, SourceError> {
    let expression = standalone_expression(tokens, end)?;
    evaluate(&expression, constants, collator, regional)
        .map_err(|(_, message)| error(directive, message))
}

fn directive_condition<'a>(
    tokens: &[Token<'a>],
    end: &Token<'a>,
    directive: &Token<'a>,
    constants: &BTreeMap<String, Value>,
    collator: &TextCollator,
    regional: &Regional,
) -> Result<bool, SourceError> {
    let (then, expression) = tokens.split_last().ok_or_else(|| {
        error(
            directive,
            "Expected a conditional compilation expression and Then",
        )
    })?;
    if !word(Some(then)).is_some_and(|name| name.eq_ignore_ascii_case("then")) {
        return Err(error(then, "Expected Then at the end of the directive"));
    }
    let value = directive_value(expression, end, directive, constants, collator, regional)?;
    regional
        .boolean(value)
        .map_err(|(_, message)| error(directive, message))
}

fn variant_expression(expression: &Expression) -> bool {
    // limit-ok: conditional expression depth capped at MAX_DEPTH (64)
    match expression {
        Expression::Name(name) => !matches!(name.as_str(), "true" | "false" | "nothing"),
        Expression::Call(name, _) => matches!(
            name.as_str(),
            "cvar" | "abs" | "int" | "fix" | "sgn" | "len" | "lenb"
        ),
        Expression::Group(inner) | Expression::Unary(_, inner) => variant_expression(inner),
        Expression::Binary(Binary::Is, ..) => false,
        Expression::Binary(_, left, right) => variant_expression(left) || variant_expression(right),
        _ => false,
    }
}

fn evaluate(
    expression: &Expression,
    constants: &BTreeMap<String, Value>,
    collator: &TextCollator,
    regional: &Regional,
) -> Result<Value, Fault> {
    let value = match expression {
        Expression::Number(source) => literal(source)?,
        Expression::Date(serial) => Value::Date(*serial),
        Expression::Text(text) => Value::Text(text.clone()),
        Expression::Name(name) => match name.as_str() {
            "true" => Value::Boolean(true),
            "false" => Value::Boolean(false),
            "nothing" => Value::Nothing,
            "null" => Value::Null,
            "empty" => Value::Empty,
            _ => {
                let name = name.trim_end_matches(['%', '&', '!', '#', '@', '$', '^']);
                compiler_constant(name)
                    .or_else(|| constants.get(name).cloned())
                    .unwrap_or(Value::Empty)
            }
        },
        Expression::Group(inner) => evaluate(inner, constants, collator, regional)?,
        Expression::Unary(operator, operand) => {
            let value = evaluate(operand, constants, collator, regional)?;
            regional.unary(*operator, value, variant_expression(operand))?
        }
        Expression::Binary(Binary::Is, left, right) => {
            match (
                evaluate(left, constants, collator, regional)?,
                evaluate(right, constants, collator, regional)?,
            ) {
                (Value::Nothing, Value::Nothing) => Value::Boolean(true),
                _ => return Err((424, "The Is operator requires object references")),
            }
        }
        Expression::Binary(operator, left, right) => {
            let variants = [variant_expression(left), variant_expression(right)];
            let left = evaluate(left, constants, collator, regional)?;
            let right = evaluate(right, constants, collator, regional)?;
            let (left, right) = regional.prepare_binary(*operator, left, right, variants)?;
            left.binary_with_variant(*operator, right, variants, Some(collator))?
        }
        Expression::Call(name, arguments) => {
            let [argument] = arguments.as_slice() else {
                return Err(INVALID);
            };
            let value = evaluate(argument, constants, collator, regional)?;
            evaluate_constant_intrinsic(name, value, regional)?
        }
        _ => return Err(INVALID),
    };
    if matches!(&value, Value::Text(text) if text.len() > MAX_CONSTANT_STRING) {
        return Err((14, "Conditional compilation string exceeds the size limit"));
    }
    Ok(value)
}

pub(crate) fn evaluate_constant_intrinsic(
    name: &str,
    value: Value,
    regional: &Regional,
) -> Result<Value, Fault> {
    let convert = |kind| {
        regional
            .prepare_conversion(value.clone(), &kind)?
            .convert_explicitly(&kind)
    };
    Ok(match name {
        "cbool" => convert(Type::Boolean)?,
        "cbyte" => convert(Type::Byte)?,
        "cint" => convert(Type::Integer)?,
        "clng" => convert(Type::Long)?,
        "clnglng" if cfg!(target_pointer_width = "64") => convert(Type::LongLong)?,
        "clngptr" => convert(Type::LONG_PTR)?,
        "csng" => convert(Type::Single)?,
        "cdbl" => convert(Type::Double)?,
        "ccur" => convert(Type::Currency)?,
        "cdate" => convert(Type::Date)?,
        "cstr" => convert(Type::String)?,
        "cvar" => value,
        "len" | "lenb" if value == Value::Null => Value::Null,
        "len" | "lenb" => {
            let text = convert(Type::String)?;
            let count = if name == "lenb" {
                text.string_byte_len()
            } else {
                text.utf16().len()
            };
            Value::Long(i32::try_from(count).map_err(|_| (6, "Overflow"))?)
        }
        "int" | "fix" => regional
            .prepare_conversion(value, &Type::Double)?
            .integral_part(name == "int")?,
        "abs" => regional
            .prepare_conversion(value, &Type::Double)?
            .absolute()?,
        "sgn" => regional.prepare_conversion(value, &Type::Double)?.sign()?,
        _ => return Err(INVALID),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coerces_directive_conditions_to_boolean_using_regional_settings() {
        let locale = "fr-FR".parse().unwrap();
        let regional = Regional::from_locale(Some(&locale));
        let collator = system_collator(Some(locale));
        let constants = BTreeMap::new();
        for (expression, expected) in [
            (r#""1,5""#, Ok(true)),
            (r#""0,000""#, Ok(false)),
            ("\"#TRUE#\"", Ok(true)),
            ("False", Ok(false)),
            ("#12/30/1899#", Ok(false)),
            (r#"CDate("29 février 2024")"#, Ok(true)),
            ("Empty", Ok(false)),
            ("Null", Err("Invalid use of Null")),
            (r#""invalid""#, Err("Type mismatch")),
        ] {
            let source = format!("#If {expression} Then\n");
            let tokens = crate::tokenize(&source).unwrap();
            let line = tokens
                .split(|token| token.kind == TokenKind::EndFile)
                .next()
                .unwrap();
            let (end, line) = line.split_last().unwrap();
            assert_eq!(
                directive_condition(&line[2..], end, &line[0], &constants, &collator, &regional)
                    .as_ref()
                    .copied()
                    .map_err(|error| error.message.as_str()),
                expected,
                "{expression}"
            );
        }
    }

    #[test]
    fn evaluates_regional_date_and_numeric_conversions_like_the_runtime() {
        let locale = "fr-FR".parse().unwrap();
        let regional = Regional::from_locale(Some(&locale));
        let collator = system_collator(Some(locale));
        let constants = BTreeMap::from([("cents".into(), Value::Integer(1))]);
        let call = |name: &str, value: &str| {
            Expression::Call(name.into(), vec![Expression::Text(value.into())])
        };
        let date = || call("cdate", "29 février 2024");
        let currency = call("ccur", "12\u{202f}345,6789\u{a0}€");
        let mixed = Expression::Binary(
            Binary::Add,
            Box::new(Expression::Text("2,5".into())),
            Box::new(Expression::Name("cents".into())),
        );
        let mask = Expression::Binary(
            Binary::And,
            Box::new(call("ccur", "6,5")),
            Box::new(Expression::Text("3,0".into())),
        );
        for (expr, expected) in [
            (date(), Value::Date(45351.)),
            (call("cdate", "(1,25 €)"), Value::Date(-1.25)),
            (currency, Value::Currency(123456789)),
            (mixed, Value::Double(3.5)),
            (mask, Value::Long(2)),
            (
                Expression::Binary(
                    Binary::Concat,
                    Box::new(Expression::Text("montant=".into())),
                    Box::new(call("ccur", "1,25 €")),
                ),
                Value::Text("montant=1,25".into()),
            ),
            (
                Expression::Binary(
                    Binary::Like,
                    Box::new(date()),
                    Box::new(Expression::Text("29/02/####".into())),
                ),
                Value::Boolean(true),
            ),
            (call("abs", "-2,5"), Value::Double(2.5)),
            (call("int", "-2,5"), Value::Double(-3.0)),
            (call("fix", "-2,5"), Value::Double(-2.0)),
            (call("sgn", "-2,5"), Value::Integer(-1)),
            (
                Expression::Call("len".into(), vec![date()]),
                Value::Long(10),
            ),
            (
                Expression::Call("lenb".into(), vec![date()]),
                Value::Long(20),
            ),
        ] {
            assert_eq!(
                evaluate(&expr, &constants, &collator, &regional),
                Ok(expected)
            );
        }
    }

    #[test]
    fn conditional_relations_use_the_platform_text_collation() {
        let locale = "tr-TR".parse().unwrap();
        let regional = Regional::from_locale(Some(&locale));
        let turkish = system_collator(Some(locale));
        let constants = BTreeMap::new();
        for (right, expected) in [("ı", true), ("i", false)] {
            let expression = Expression::Binary(
                Binary::Equal,
                Box::new(Expression::Text("I".into())),
                Box::new(Expression::Text(right.into())),
            );
            assert_eq!(
                evaluate(&expression, &constants, &turkish, &regional),
                Ok(Value::Boolean(expected)),
            );
        }
    }
}
