// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

use super::{Binding, Slots, trace_value, watched_value_eq};
use crate::{
    Value,
    array::{SUBSCRIPT, VbaArray},
    collation::TextCollator,
    regional::Regional,
    syntax::{Binary, Expression, ModuleCode, Type, standalone_expression},
    tokenize,
    value::{Fault, builtin_constant, literal},
};

const MAX_SOURCE_BYTES: usize = 4096;
const MAX_VALUE_BYTES: usize = 16 * 1024;

pub(super) struct DebugExpressionContext<'a> {
    today: Option<chrono::NaiveDate>,
    scope: &'a Slots,
    owner: &'a Slots,
    owner_is_class: bool,
    module: &'a ModuleCode,
    regional: &'a Regional,
    text: Option<&'a TextCollator>,
}

impl<'a> DebugExpressionContext<'a> {
    pub(super) fn new(
        today: Option<chrono::NaiveDate>,
        scope: &'a Slots,
        owner: &'a Slots,
        owner_is_class: bool,
        module: &'a ModuleCode,
        regional: &'a Regional,
        text: Option<&'a TextCollator>,
    ) -> Self {
        Self {
            today,
            scope,
            owner,
            owner_is_class,
            module,
            regional,
            text,
        }
    }

    pub(super) fn evaluate(&self, source: &str) -> Result<String, String> {
        self.scalar(&parse(source)?)
            .map(|(value, _)| trace_value(&value))
    }

    pub(super) fn test(&self, condition: &DebugCondition) -> Result<bool, String> {
        condition.matches_value(self.condition_value(condition)?)
    }

    pub(super) fn condition_value(&self, condition: &DebugCondition) -> Result<Value, String> {
        self.scalar(&condition.expression).map(|(value, _)| value)
    }

    pub(super) fn break_on_change(&self, source: &str) -> Result<DebugCondition, String> {
        let expression = parse(source)?;
        let initial = self.scalar(&expression)?.0;
        Ok(DebugCondition { expression, initial: Some(initial) })
    }

    // The Boolean is the declared Variant flag used by VBA operators. The value may
    // have a narrower subtype even when it came through a ByRef Variant binding.
    fn scalar(&self, expression: &Expression) -> Result<(Value, bool), String> {
        let (value, variant) = match expression {
            Expression::Number(text) => (literal(text).map_err(display_fault)?, false),
            Expression::Date(serial) => (Value::Date(*serial), false),
            Expression::Text(text) => (Value::Text(text.clone()), false),
            Expression::Name(name) => self.name(name)?,
            Expression::Call(name, arguments)
                if inspection_function(name) && self.binding(name).is_none()
                    && !self.module.procedures.iter().any(|item| item.name == *name) =>
            {
                (self.inspect_function(name, arguments)?, false)
            }
            Expression::Member { object, name, arguments }
                if inspection_function(name)
                    && matches!(object.as_ref(), Expression::Name(library)
                        if library == "vba" && self.binding(library).is_none()) =>
            {
                (self.inspect_function(name, arguments)?, false)
            }
            Expression::Call(name, arguments)
                if matches!(name.as_str(), "lbound" | "ubound") && self.binding(name).is_none() =>
            {
                (self.array_bound(arguments, name == "ubound")?, false)
            }
            Expression::Call(name, arguments) => self.array_element(name, arguments)?,
            Expression::Index(array, indexes) => self.nested_element(array, indexes)?,
            Expression::Binary(Binary::Is, left, right) => {
                let left = self.inspection_operand(left)?;
                let right = self.inspection_operand(right)?;
                if !left.is_object() || !right.is_object() {
                    return Err(display_fault((424, "The Is operator requires object references")));
                }
                (Value::Boolean(left == right), false)
            }
            Expression::Member { object, name, arguments }
                if matches!(name.as_str(), "lbound" | "ubound")
                    && matches!(object.as_ref(), Expression::Name(library)
                        if library == "vba" && self.binding(library).is_none()) =>
            {
                (self.array_bound(arguments, name == "ubound")?, false)
            }
            Expression::Member { object, name, arguments } => self.member_value(object, name, arguments)?,
            Expression::Group(inner) => return self.scalar(inner),
            Expression::Unary(operator, inner) => {
                let (value, variant) = self.scalar(inner)?;
                (
                    self.regional
                        .unary(*operator, value, variant)
                        .map_err(display_fault)?,
                    variant,
                )
            }
            Expression::Binary(operator, left, right) if !matches!(operator, Binary::Is) => {
                let (left, left_variant) = self.scalar(left)?;
                let (right, right_variant) = self.scalar(right)?;
                let variants = [left_variant, right_variant];
                let (left, right) = self
                    .regional
                    .prepare_binary(*operator, left, right, variants)
                    .map_err(display_fault)?;
                (
                    left.binary_with_variant(*operator, right, variants, self.text)
                        .map_err(display_fault)?,
                    left_variant || right_variant,
                )
            }
            _ => {
                return Err("Debugger expressions support only scalar values and operators".into());
            }
        };
        if matches!(value, Value::Array(_) | Value::Object(_) | Value::Instance(_) | Value::Nothing | Value::Record(_)) {
            return Err("Debugger expressions support only scalar values and operators".into());
        }
        if value.is_string() && value.string_byte_len() > MAX_VALUE_BYTES {
            return Err("Debugger expression exceeds the string size limit".into());
        }
        Ok((value, variant))
    }

    fn member_value(&self, object: &Expression, name: &str, arguments: &[Expression]) -> Result<(Value, bool), String> {
        let (value, variant) = self.stored_member(object, name, !arguments.is_empty())?;
        if arguments.is_empty() {
            return Ok((value, variant));
        }
        let Value::Array(array) = value else {
            return Err(format!("Debugger cannot index {name} as an array"));
        };
        self.indexed_value(name, &array, variant, arguments)
    }

    fn stored_member(&self, object: &Expression, name: &str, allow_array: bool) -> Result<(Value, bool), String> {
        let (base, suffix) = Type::identifier_suffix(name);
        if self.owner_is_class && matches!(object, Expression::Name(owner) if owner == "me") {
            return read_binding(
                self.owner.get(base).ok_or("Debugger expressions cannot invoke a class property getter")?,
                base, suffix, allow_array,
            );
        }
        match self.stored_receiver(object)? {
            Value::Record(owner) => {
                let (index, (_, kind)) = owner.layout.fields.iter().enumerate()
                    .find(|(_, (field, _))| field == base)
                    .ok_or_else(|| format!("Debugger cannot find record field {name}"))?;
                if suffix.is_some_and(|suffix| !kind.matches_identifier_suffix(&suffix)) {
                    return Err(format!("Type-declaration character does not match {name}"));
                }
                if !allow_array && matches!(kind, Type::Array(_, _)) {
                    return Err("Debugger cannot inspect an entire array field".into());
                }
                Ok((owner.read(index), *kind == Type::Variant))
            }
            Value::Instance(instance) if instance.1.is_none() => {
                let module = instance.0.module.code.as_ref();
                if !module.declarations.iter().any(|field| {
                    field.name == base && (field.public || std::ptr::eq(self.module, module))
                }) {
                    return Err(format!("Debugger cannot inspect {name} as a visible class field"));
                }
                let fields = instance.0.fields.borrow();
                let field = fields.get(base).ok_or_else(|| format!("Debugger cannot find class field {name}"))?;
                read_binding(field, base, suffix, allow_array)
            }
            _ => Err("Debugger member access requires a stored record or a direct class instance".into()),
        }
    }

    fn stored_receiver(&self, expression: &Expression) -> Result<Value, String> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        match expression {
            Expression::Name(name) => self.name(name).map(|(value, _)| value),
            Expression::Member { object, name, arguments } => {
                self.member_value(object, name, arguments).map(|(value, _)| value)
            }
            Expression::Call(name, arguments) => self.array_element(name, arguments).map(|(value, _)| value),
            Expression::Index(array, indexes) => self.nested_element(array, indexes).map(|pair| pair.0),
            Expression::Group(inner) => self.stored_receiver(inner),
            _ => Err("Debugger member access requires a stored record or a direct class instance".into()),
        }
    }

    fn array_element(&self, name: &str, arguments: &[Expression]) -> Result<(Value, bool), String> {
        let (base, suffix) = Type::identifier_suffix(name);
        let binding = self
            .binding(base)
            .ok_or("Debugger expressions cannot call VBA procedures or host members")?;
        let (value, variant) = read_binding(binding, base, suffix, true)?;
        let Value::Array(array) = value else {
            return Err(format!("Debugger cannot index {base} as an array"));
        };
        self.indexed_value(base, &array, variant, arguments)
    }

    fn indexed_value(&self, name: &str, array: &VbaArray, variant: bool, arguments: &[Expression]) -> Result<(Value, bool), String> {
        if arguments.len() != array.bounds().len() {
            return Err(display_fault(SUBSCRIPT));
        }
        let indexes: Vec<_> = arguments
            .iter()
            .map(|expression| -> Result<i32, String> {
                let (value, _) = self.scalar(expression)?;
                match value.convert(&Type::Long).map_err(display_fault)? {
                    Value::Long(index) => Ok(index),
                    _ => unreachable!("conversion to Long returned a different type"),
                }
            })
            .collect::<Result<_, _>>()?;
        let variant = variant || array.element == Type::Variant;
        let value = array
            .inspect_element(&indexes, |value| match value {
                _ if value.is_string() && value.string_byte_len() > MAX_VALUE_BYTES => None,
                _ => Some(value.clone()),
            })
            .map_err(display_fault)?
            .ok_or_else(|| format!("Debugger cannot inspect {name} element as a bounded scalar"))?;
        Ok((value, variant))
    }

    fn nested_element(&self, array: &Expression, indexes: &[Expression]) -> Result<(Value, bool), String> {
        let Value::Array(value) = self.inspection_operand(array)? else {
            return Err(display_fault((13, "Expected an array")));
        };
        self.indexed_value("nested array", &value, true, indexes)
    }

    // Intermediate arrays and references may be inspected without invoking
    // default members. Only scalar results can leave the evaluator.
    fn inspection_operand(&self, operand: &Expression) -> Result<Value, String> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        Ok(match operand {
            Expression::Group(inner) => return self.inspection_operand(inner),
            Expression::Name(id) if id == "nothing" => Value::Nothing,
            Expression::Name(id) if self.binding(Type::identifier_suffix(id).0).is_some() => {
                let (base, suffix) = Type::identifier_suffix(id);
                read_binding(self.binding(base).unwrap(), base, suffix, true)?.0
            }
            Expression::Call(id, args) if self.binding(Type::identifier_suffix(id).0).is_some() => {
                self.array_element(id, args)?.0
            }
            Expression::Index(array, indexes) => self.nested_element(array, indexes)?.0,
            Expression::Member { object, name, arguments } if arguments.is_empty() => {
                self.stored_member(object, name, true)?.0
            }
            Expression::Member { object, name, arguments } if !matches!(
                object.as_ref(), Expression::Name(id) if id == "vba" && self.binding(id).is_none()
            ) => self.member_value(object, name, arguments)?.0,
            _ => self.scalar(operand)?.0,
        })
    }

    fn inspect_function(&self, name: &str, arguments: &[Expression]) -> Result<Value, String> {
        let [argument] = arguments else {
            return Err(display_fault((450, "Wrong number of arguments")));
        };
        let value = self.inspection_operand(argument)?;
        if name == "isobject" {
            return Ok(Value::Boolean(value.is_object()));
        }
        if name == "typename" {
            return Ok(Value::Text(super::stored_type_name(&value).ok_or("Unknown type")?));
        }
        if value.is_object() {
            return Err("Debugger cannot evaluate an object's default member".into());
        }
        Ok(match name {
            "isdate" => Value::Boolean(match value {
                Value::Date(serial) => crate::date::validate(serial).is_ok(),
                Value::Text(text) => crate::date::parse_localized_with_date(
                    &text, self.regional, || self.today,
                ).is_ok(),
                _ => false,
            }),
            "isnumeric" => Value::Boolean(match value {
                Value::Date(_) | Value::Empty => false,
                Value::Boolean(_) => true,
                Value::Text(_) => self.regional
                    .prepare_conversion_with_date(value, &Type::Double, || self.today)
                    .and_then(|value| value.convert(&Type::Double))
                    .is_ok_and(|value| value.worksheet_number().is_some()),
                _ => value.worksheet_number().is_some(),
            }),
            "vartype" => Value::Integer(value.type_code()),
            "isarray" => Value::Boolean(matches!(value, Value::Array(_))),
            "isempty" => Value::Boolean(value == Value::Empty),
            "isnull" => Value::Boolean(value == Value::Null),
            "ismissing" => Value::Boolean(value == Value::Missing),
            "iserror" => Value::Boolean(matches!(value, Value::Error(_) | Value::Missing)),
            _ => unreachable!("checked inspection function"),
        })
    }

    fn array_bound(&self, arguments: &[Expression], upper: bool) -> Result<Value, String> {
        let (array, dimension) = match arguments {
            [array] | [array, Expression::Omitted] => (array, 1),
            [array, dimension] => {
                let Value::Long(dimension) = self.scalar(dimension)?.0
                    .convert(&Type::Long)
                    .map_err(display_fault)?
                else {
                    unreachable!("conversion to Long returned a different type");
                };
                (array, dimension)
            }
            _ => return Err(display_fault((450, "Wrong number of arguments"))),
        };
        let value = self.inspection_operand(array)?;
        match value {
            Value::Array(array) => array.bound(dimension, upper).map(Value::Long),
            _ => Err((13, "Expected an array")),
        }
        .map_err(display_fault)
    }

    fn name(&self, name: &str) -> Result<(Value, bool), String> {
        match name {
            "true" => return Ok((Value::Boolean(true), false)),
            "false" => return Ok((Value::Boolean(false), false)),
            "empty" => return Ok((Value::Empty, true)),
            "null" => return Ok((Value::Null, true)),
            _ => {}
        }
        let (base, suffix) = Type::identifier_suffix(name);
        if let Some(binding) = self.binding(base) {
            return read_binding(binding, base, suffix, false);
        }
        builtin_constant(name)
            .map(|value| (value, false))
            .ok_or_else(|| format!("Unknown variable in the paused frame: {name}"))
    }

    fn binding(&self, name: &str) -> Option<&Binding> {
        self.scope.get(name).or_else(|| self.owner.get(name))
    }
}

/// A compiled read-only expression for a conditional debugger stop.
pub struct DebugCondition {
    expression: Expression,
    initial: Option<Value>,
}

impl DebugCondition {
    pub fn compile(source: &str) -> Result<Self, String> {
        Ok(Self {
            expression: parse(source)?,
            initial: None,
        })
    }

    /// Test a previously evaluated scalar using the same rules as Run Until.
    pub fn matches_value(&self, value: Value) -> Result<bool, String> {
        if let Some(initial) = &self.initial {
            return Ok(Self::value_changed(initial, &value));
        }
        match value {
            Value::Boolean(value) => Ok(value),
            Value::Empty => Ok(false),
            value => value.worksheet_number()
                .map(|number| number != 0.0)
                .ok_or_else(|| "Debugger break condition must return a Boolean or number".into()),
        }
    }

    /// Compare debugger snapshots using the same subtype-aware rules as a local watch.
    pub fn value_changed(before: &Value, after: &Value) -> bool {
        !watched_value_eq(before, after)
    }
}

fn parse(source: &str) -> Result<Expression, String> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err("Debugger expression exceeds the source size limit".into());
    }
    let source = source.trim();
    let source = source.strip_prefix('?').unwrap_or(source);
    let tokens = tokenize(source).map_err(|error| error.to_string())?;
    let (end, tokens) = tokens.split_last().expect("tokenizer always emits EOF");
    standalone_expression(tokens, end).map_err(|error| error.to_string())
}

fn inspection_function(name: &str) -> bool {
    matches!(name, "isdate" | "isnumeric" | "isobject" | "typename" | "vartype" | "isarray" | "isempty" | "isnull" | "ismissing" | "iserror")
}

fn read_binding(
    binding: &Binding,
    name: &str,
    suffix: Option<Type>,
    allow_array: bool,
) -> Result<(Value, bool), String> {
    let declared = binding.declared_kind();
    if suffix.is_some_and(|suffix| !declared.matches_identifier_suffix(&suffix)) {
        return Err(format!("Type-declaration character does not match {name}"));
    }
    let value = binding
        .slot
        .borrow()
        .inspect_stored(|value| match value {
            Value::Array(_) if !allow_array => None,
            Value::Object(_) | Value::Nothing if !allow_array => None,
            _ if value.is_string() && value.string_byte_len() > MAX_VALUE_BYTES => None,
            _ => Some(value.clone()),
        })
        .flatten()
        .ok_or_else(|| format!("Debugger cannot inspect {name} as a bounded scalar"))?;
    Ok((value, declared == Type::Variant))
}

fn display_fault((number, message): Fault) -> String {
    format!("VBA error {number}: {message}")
}
