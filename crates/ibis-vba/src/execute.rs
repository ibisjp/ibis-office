// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! In-memory execution of procedural VBA modules.

use crate::host::{InputBoxRequest, MessageBoxRequest, NoHost, SequentialInput};
use crate::syntax::PropertyKind;
use crate::syntax::{
    Binary, CaseClause, Declaration, Expression, InputMode, Instruction, LoopCondition, LoopKind, ModuleCode,
    Parameter, PrintItem, Procedure, Statement, Type,
};
use crate::value::{Fault, MAX_TEXT_BYTES, double_assignment_fault, literal};
use crate::{Host, HostError, Module, ObjectHandle, SourceError, SourceRange, Value};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    fmt,
    io::{BufRead, Read, Seek, SeekFrom, Write},
    rc::{Rc, Weak},
    sync::atomic::{AtomicU64, Ordering},
};

mod binary_input;
mod debug_expression;
mod dictionary;
mod records;
mod regexp;
mod suspended;
mod user_forms;
pub use debug_expression::DebugCondition;
use debug_expression::DebugExpressionContext;

const STATEMENT_BUDGET: usize = 100_000;
const MAX_CALL_DEPTH: usize = 48;
const MAX_CLASS_INSTANCES: usize = 4096;
static NEXT_EVENT_CONNECTION: AtomicU64 = AtomicU64::new(1);
const MAX_TRACE_EVENTS: usize = 1024;
const MAX_TRACE_LOCALS: usize = 16;
const MAX_TRACE_TEXT: usize = 80;

struct HostArguments<'a> {
    count: usize,
    source: Vec<(usize, &'a Expression)>,
}

fn automation_reference_matches(value: &Value, kind: i16, output_only: bool) -> bool {
    // Automation's interface and native integer tags retain their pointer
    // types at the host boundary while mapping to the equivalent VBA type.
    if kind & 8192 != 0 {
        // SAFEARRAY wire types without a native VBA element subtype are
        // decoded by the host into a wider typed array or a Variant array.
        let element = match kind & !8192 {
            13 => 9,
            16 => 2,
            18 | 22 => 3,
            19 | 23 => 20,
            10 | 14 | 21 => 12,
            other => other,
        };
        return value.type_code() == (8192 | element) || (output_only && *value == Value::Empty);
    }
    let kind = match kind {
        13 => 9, // IUnknown and IDispatch are both Object.
        16 => 2, // VT_I1 widens to Integer.
        18 => 3, // VT_UI2 widens to Long.
        19 | 23 => 20, // VT_UI4 and VT_UINT need LongLong.
        21 => 14, // VT_UI8 needs Decimal to preserve the complete range.
        22 => 3, // VT_INT is a 32-bit VBA Long.
        _ => kind,
    };
    kind == 12 || value.type_code() == kind || (output_only && *value == Value::Empty)
}

#[derive(Clone, Debug, PartialEq)]
pub struct RuntimeError {
    pub number: i32,
    pub range: Option<SourceRange>,
    pub message: String,
    raised: Option<Box<RaisedError>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct RaisedError {
    source: String,
    help_file: String,
    help_context: i32,
}

impl RuntimeError {
    pub fn new(number: i32, range: Option<SourceRange>, message: impl Into<String>) -> Self {
        Self {
            number,
            range,
            message: message.into(),
            raised: None,
        }
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(range) = self.range {
            write!(f, "{}:{}: ", range.line, range.column)?;
        }
        write!(f, "VBA error {}: {}", self.number, self.message)
    }
}

impl std::error::Error for RuntimeError {}

fn default_error_description(number: i32) -> &'static str {
    match number {
        3 => "Return without GoSub",
        5 => "Invalid procedure call or argument",
        6 => "Overflow",
        9 => "Subscript out of range",
        11 => "Division by zero",
        13 => "Type mismatch",
        14 => "Out of string space",
        20 => "Resume without error",
        28 => "Out of stack space",
        35 => "Sub or Function not defined",
        91 => "Object variable or With block variable not set",
        92 => "For loop not initialized",
        93 => "Invalid pattern string",
        94 => "Invalid use of Null",
        424 => "Object required",
        429 => "ActiveX component can't create object",
        438 => "Object doesn't support this property or method",
        449 => "Argument not optional",
        450 => "Wrong number of arguments or invalid property assignment",
        457 => "This key is already associated with an element of this collection",
        _ => "Application-defined or object-defined error",
    }
}

#[derive(Debug, PartialEq)]
pub struct Evaluation {
    pub value: Value,
    pub immediate_output: Vec<String>,
    pub ended: bool,
}

type Slots = BTreeMap<String, Binding>;

#[derive(Clone)]
struct Binding {
    slot: Rc<RefCell<Variable>>,
    // A ByRef Variant is Variant in expressions. Assignment still uses the original slot type.
    variant_reference: bool,
}

impl Binding {
    fn declared_kind(&self) -> Type {
        if self.variant_reference {
            Type::Variant
        } else {
            self.slot.borrow().kind.clone()
        }
    }
}

impl From<Rc<RefCell<Variable>>> for Binding {
    fn from(slot: Rc<RefCell<Variable>>) -> Self {
        Self {
            slot,
            variant_reference: false,
        }
    }
}

struct Variable {
    kind: Type,
    value: Value,
    read_only: bool,
    auto_new: bool,
    event_connection: Option<u64>,
    param_entries: Option<Vec<Rc<RefCell<Variable>>>>,
    array_locks: usize,
    array_iterations: usize,
    element: Option<ArrayElement>,
    record_field: Option<RecordField>,
    record_aliases: BTreeMap<usize, Weak<RefCell<Variable>>>,
}

struct RecordField {
    owner: Rc<RefCell<Variable>>,
    index: usize,
    _receivers: Vec<ClassObject>,
}

struct ArrayElement {
    owner: Rc<RefCell<Variable>>,
    indexes: Vec<i32>,
}

impl Drop for ArrayElement {
    fn drop(&mut self) {
        self.owner.borrow_mut().array_locks -= 1;
    }
}

struct ArrayIteration(Rc<RefCell<Variable>>);

impl ArrayIteration {
    fn begin(owner: Rc<RefCell<Variable>>) -> Self {
        owner.borrow_mut().array_iterations += 1;
        Self(owner)
    }
}

impl Drop for ArrayIteration {
    fn drop(&mut self) {
        self.0.borrow_mut().array_iterations -= 1;
    }
}

const ARRAY_LOCKED: Fault = (10, "This array is fixed or temporarily locked");

impl Variable {
    fn inspect_watchable<R>(&self, inspect: impl FnOnce(&Value) -> R) -> Option<R> {
        self.inspect_stored(|value| {
            let bounded_scalar = match value {
                Value::Array(_) | Value::Object(_) | Value::Instance(_) | Value::Nothing | Value::Record(_) => false,
                Value::Text(text) => text.len() <= MAX_TEXT_BYTES,
                Value::Utf16(units) => units.len() <= MAX_TEXT_BYTES / 2,
                Value::ByteString(bytes) => bytes.len() <= MAX_TEXT_BYTES,
                _ => true,
            };
            bounded_scalar.then(|| inspect(value))
        }).flatten()
    }

    fn inspect_stored<R>(&self, inspect: impl FnOnce(&Value) -> R) -> Option<R> {
        if self.param_entries.is_some() {
            return None;
        }
        if self.record_field.is_some() {
            return Some(inspect(&self.read()));
        }
        if let Some(element) = &self.element {
            let owner = element.owner.borrow();
            let array = owner.array_contents()?;
            return array.inspect_element(&element.indexes, inspect).ok();
        }
        Some(inspect(&self.value))
    }

    fn read(&self) -> Value {
        if let Some(field) = &self.record_field {
            let Value::Record(record) = field.owner.borrow().read() else { unreachable!("fixed record field") };
            return record.read(field.index);
        }
        if let Some(element) = &self.element {
            let owner = element.owner.borrow();
            let Some(array) = owner.array_contents() else {
                unreachable!("array address is held by a live reference")
            };
            return array.get(&element.indexes).expect("locked array bounds");
        }
        match &self.param_entries {
            Some(entries) => Value::Array(Box::new(crate::VbaArray::from_values(
                0,
                entries.iter().map(|entry| entry.borrow().read()).collect(),
            ))),
            None => self.value.clone(),
        }
    }

    fn array_locked(&self) -> bool {
        self.array_locks != 0 || self.array_iterations != 0
    }

    fn record_children_locked(&self) -> bool {
        self.record_aliases.values().filter_map(Weak::upgrade).any(|child| {
            let child = child.borrow();
            child.array_locked() || child.record_children_locked()
        })
    }

    fn array_contents(&self) -> Option<Cow<'_, crate::VbaArray>> {
        if self.record_field.is_some() {
            return match self.read() {
                Value::Array(array) => Some(Cow::Owned(*array)),
                _ => None,
            };
        }
        match &self.value {
            Value::Array(array) => Some(Cow::Borrowed(array)),
            _ => None,
        }
    }

    fn put_array_element(&mut self, indexes: Vec<i32>, value: Value) -> Result<(), Fault> {
        if self.array_iterations != 0 {
            return Err(ARRAY_LOCKED);
        }
        if self.record_field.is_some() {
            let Some(array) = self.array_contents() else { return Err(crate::value::MISMATCH) };
            let mut array = array.into_owned();
            array.insert(indexes, value)?;
            return self.write_contents(Value::Array(Box::new(array)));
        }
        let Value::Array(array) = &mut self.value else { return Err(crate::value::MISMATCH) };
        array.insert(indexes, value)
    }

    fn write(&mut self, value: Value) -> Result<(), Fault> {
        if self.array_locked() || self.record_children_locked() {
            return Err(ARRAY_LOCKED);
        }
        self.write_contents(value)
    }

    fn write_contents(&mut self, value: Value) -> Result<(), Fault> {
        if let Some(field) = &self.record_field {
            let mut owner = field.owner.borrow_mut();
            let Value::Record(mut record) = owner.read() else { return Err(crate::value::MISMATCH) };
            record.write(field.index, value);
            owner.write_contents(Value::Record(record))
        } else if let Some(element) = &self.element {
            element.owner.borrow_mut().put_array_element(element.indexes.clone(), value)
        } else {
            if let Some(connection) = &mut self.event_connection {
                *connection = if matches!(value, Value::Instance(_) | Value::Object(_)) {
                    NEXT_EVENT_CONNECTION.fetch_add(1, Ordering::Relaxed)
                } else {
                    0
                };
            }
            self.value = value;
            Ok(())
        }
    }
}

fn new_slot(kind: Type, value: Value) -> Rc<RefCell<Variable>> {
    Rc::new(RefCell::new(Variable {
        kind,
        value,
        read_only: false,
        auto_new: false,
        event_connection: None,
        param_entries: None,
        array_locks: 0,
        array_iterations: 0,
        element: None,
        record_field: None,
        record_aliases: BTreeMap::new(),
    }))
}

fn declaration_slot(declaration: &Declaration) -> Rc<RefCell<Variable>> {
    let kind = declaration.kind.clone();
    let slot = match &declaration.constant {
        Some(value) => Rc::new(RefCell::new(Variable {
            kind,
            value: value.clone(),
            read_only: true,
            auto_new: false,
            event_connection: None,
            param_entries: None,
            array_locks: 0,
            array_iterations: 0,
            element: None,
            record_field: None,
            record_aliases: BTreeMap::new(),
        })),
        None => new_slot(kind.clone(), Value::default_for(&kind)),
    };
    {
        let mut variable = slot.borrow_mut();
        variable.auto_new = declaration.auto_new;
        variable.event_connection = declaration.with_events.then_some(0);
    }
    slot
}

fn declare(scope: &mut Slots, declaration: &Declaration) -> Result<(), RuntimeError> {
    if scope.contains_key(&declaration.name) {
        return Err(RuntimeError::new(
            35,
            Some(declaration.range),
            format!("Duplicate declaration {}", declaration.name),
        ));
    }
    scope.insert(
        declaration.name.clone(),
        declaration_slot(declaration).into(),
    );
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceKind {
    Call,
    Statement,
    Return,
    Error(i32),
}

#[derive(Debug, PartialEq, Eq)]
pub struct TraceLocal {
    pub name: String,
    pub value: String,
    pub watchable: bool,
}

/// Commands returned by a debugger while the interpreter is stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebugAction {
    Continue,
    StepInto,
    StepOver,
    StepOut,
    SetNextStatement { line: u32 },
    /// Move to the executable statement containing this source byte offset.
    SetNextStatementAt { offset: usize, line: u32 },
    Stop,
}

#[derive(Clone, Copy, Debug)]
pub struct DebugLocation<'a> {
    pub procedure: &'a str,
    pub module: Option<&'a str>,
    pub range: SourceRange,
    pub depth: usize,
    /// Identifies this invocation within the current interpreter run.
    pub frame_id: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugLocalWatch<'a> {
    pub frame_id: u64,
    pub name: &'a str,
}

/// An active VBA procedure with the source location that invoked it in its caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DebugCallFrame {
    pub procedure: String,
    pub module: Option<String>,
    pub call_site: Option<SourceRange>,
}

pub struct DebugStop<'a> {
    pub location: DebugLocation<'a>,
    pub breakpoint: bool,
    /// A matching condition or an evaluation error paused this frame.
    pub conditional_stop: Option<Result<(), String>>,
    /// The watched scalar changed before this statement executed.
    pub local_changed: Option<DebugLocalWatch<'a>>,
    /// The armed local's invocation is still active.
    pub watch_frame_alive: bool,
    pub locals: Vec<TraceLocal>,
    pub locals_truncated: bool,
    pub rejected_line: Option<u32>,
    /// The entry procedure is first and the stopped procedure is last.
    pub call_stack: &'a [DebugCallFrame],
    frame_slots: &'a [DebugFrameSlots],
    expressions: DebugExpressionContext<'a>,
}

impl DebugStop<'_> {
    /// Inspect a scalar expression using the current frame without running VBA code.
    pub fn evaluate_expression(&self, source: &str) -> Result<String, String> {
        self.expressions.evaluate(source)
    }

    /// Inspect caller locals in nearest-caller order while the interpreter is paused.
    /// Each entry includes whether locals were omitted at the preview limit.
    pub fn caller_locals(&self) -> impl Iterator<Item = (Vec<TraceLocal>, bool)> + '_ {
        self.frame_slots.iter().rev().skip(1).map(DebugFrameSlots::preview)
    }

    /// Capture the current scalar value for a conditional stop on its next change.
    pub fn break_on_change(&self, source: &str) -> Result<DebugCondition, String> {
        self.expressions.break_on_change(source)
    }

    /// Validate a stop condition in the current frame without resuming it.
    pub fn test_condition(&self, condition: &DebugCondition) -> Result<bool, String> {
        self.expressions.test(condition)
    }

    pub fn condition_value(&self, condition: &DebugCondition) -> Result<Value, String> {
        self.expressions.condition_value(condition)
    }
}

/// A host can block in `stopped` while its debug controls decide how to resume.
/// The interpreter keeps the original call frames and variable references.
pub trait Debugger {
    fn start_paused(&self) -> bool {
        false
    }

    fn stop_requested(&self) -> bool {
        false
    }

    fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool;

    /// Supply a compiled condition to evaluate before a statement in this frame.
    fn break_condition(&self, _location: DebugLocation<'_>) -> Option<&DebugCondition> {
        None
    }

    /// Evaluate a debugger's conditions against the current frame. Returning
    /// an error stops the debugger without raising a VBA runtime error.
    fn check_break_conditions(
        &mut self,
        location: DebugLocation<'_>,
        evaluate: &mut dyn FnMut(&DebugCondition) -> Result<Value, String>,
    ) -> Option<Result<(), String>> {
        self.break_condition(location)
            .and_then(|condition| match evaluate(condition).and_then(|value| condition.matches_value(value)) {
                Ok(false) => None,
                Ok(true) => Some(Ok(())),
                Err(error) => Some(Err(error)),
            })
    }

    fn frame_exited(&mut self, _frame_id: u64) {}

    fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction;

    /// Select one scalar local from the most recent stop, or keep its existing watch.
    /// This is sampled after each stop, before any further VBA instruction executes.
    fn watched_local(&self) -> Option<DebugLocalWatch<'_>> {
        None
    }
}

// Host handles require a callback and cannot be inspected by a paused watch.
fn stored_type_name(value: &Value) -> Option<String> {
    let name = match value {
        Value::Empty => "Empty",
        Value::Null => "Null",
        Value::Missing | Value::Error(_) => "Error",
        Value::Array(array) => return Some(array.type_name()),
        Value::Nothing => "Nothing",
        Value::Byte(_) => "Byte",
        Value::Integer(_) => "Integer",
        Value::Long(_) => "Long",
        Value::LongLong(_) => "LongLong",
        Value::Single(_) => "Single",
        Value::Double(_) => "Double",
        Value::Date(_) => "Date",
        Value::Currency(_) => "Currency",
        Value::Decimal(_) => "Decimal",
        Value::Boolean(_) => "Boolean",
        Value::Text(_) | Value::Utf16(_) | Value::ByteString(_) => "String",
        Value::Instance(instance) => instance.0.type_name.as_ref(),
        Value::Record(record) => record.name(),
        Value::Object(_) => return None,
    };
    Some(name.to_owned())
}

fn watched_value_eq(previous: &Value, current: &Value) -> bool {
    match (previous, current) {
        (Value::Single(a), Value::Single(b)) if a.is_nan() && b.is_nan() => a.to_bits() == b.to_bits(),
        (Value::Double(a), Value::Double(b)) if a.is_nan() && b.is_nan() => a.to_bits() == b.to_bits(),
        (a, b) => a == b,
    }
}

struct ActiveLocalWatch {
    frame_id: u64,
    name: String,
    slot: Weak<RefCell<Variable>>,
    previous: Value,
}

#[derive(Default)]
struct DebugFrameSlots {
    count: usize,
    slots: Vec<(String, Weak<RefCell<Variable>>)>,
}

impl DebugFrameSlots {
    fn refresh(&mut self, scope: &Slots) {
        let locals = scope.iter().take(MAX_TRACE_LOCALS);
        if self.count != scope.len()
            || locals.clone().zip(&self.slots).any(|((name, binding), (previous, slot))| {
                name != previous || Rc::as_ptr(&binding.slot) != slot.as_ptr()
            })
        {
            self.count = scope.len();
            self.slots = locals.map(|(name, binding)| (name.clone(), Rc::downgrade(&binding.slot))).collect();
        }
    }

    fn preview(&self) -> (Vec<TraceLocal>, bool) {
        let locals = self.slots.iter().filter_map(|(name, slot)| {
            let slot = slot.upgrade()?;
            Some(snapshot_local(name, &slot))
        }).collect();
        (locals, self.count > MAX_TRACE_LOCALS)
    }
}

impl ActiveLocalWatch {
    fn selection(&self) -> DebugLocalWatch<'_> {
        DebugLocalWatch {
            frame_id: self.frame_id,
            name: &self.name,
        }
    }

    fn changed(&mut self) -> bool {
        let Some(slot) = self.slot.upgrade() else {
            return false;
        };
        slot.borrow()
            .inspect_watchable(|value| {
                let equal = watched_value_eq(&self.previous, value);
                if !equal {
                    self.previous = value.clone();
                }
                !equal
            })
            .unwrap_or(false)
    }
}

#[derive(Default)]
enum DebugStep {
    #[default]
    Continue,
    Into,
    AtDepth(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub struct TraceEvent {
    pub procedure: Rc<str>,
    pub module: Option<Rc<str>>,
    pub depth: usize,
    pub location: Option<SourceRange>,
    pub kind: TraceKind,
    pub locals: Vec<TraceLocal>,
    pub locals_truncated: bool,
}

#[derive(Default)]
pub struct ExecutionTrace {
    pub events: Vec<TraceEvent>,
    pub truncated: bool,
}

#[derive(Default)]
struct Recorder {
    trace: ExecutionTrace,
    stack: Vec<(Rc<str>, Option<Rc<str>>)>,
}

impl Recorder {
    fn record(&mut self, kind: TraceKind, location: Option<SourceRange>, scope: Option<&Slots>) {
        let Some((procedure, module)) = self.stack.last() else {
            return;
        };
        if self.trace.events.len() == MAX_TRACE_EVENTS {
            self.trace.truncated = true;
            return;
        }
        let locals = scope.map_or_else(Vec::new, snapshot_locals);
        self.trace.events.push(TraceEvent {
            procedure: Rc::clone(procedure),
            module: module.clone(),
            depth: self.stack.len() - 1,
            location,
            kind,
            locals,
            locals_truncated: scope.is_some_and(|scope| scope.len() > MAX_TRACE_LOCALS),
        });
    }
}

fn snapshot_locals(scope: &Slots) -> Vec<TraceLocal> {
    scope
        .iter()
        .take(MAX_TRACE_LOCALS)
        .map(|(name, variable)| snapshot_local(name, &variable.slot))
        .collect()
}

fn snapshot_local(name: &str, slot: &RefCell<Variable>) -> TraceLocal {
    let variable = slot.borrow();
    TraceLocal {
        name: name.chars().take(MAX_TRACE_TEXT).collect(),
        value: trace_local_value(&variable),
        watchable: name.chars().nth(MAX_TRACE_TEXT).is_none()
            && variable.inspect_watchable(|_| ()).is_some(),
    }
}

fn trace_local_value(variable: &Variable) -> String {
    if let Some(parameters) = &variable.param_entries {
        return format!("Variant({} arguments)", parameters.len());
    }
    if let Some(element) = &variable.element
        && let Value::Array(array) = &element.owner.borrow().value
    {
        return array
            .inspect_element(&element.indexes, trace_value)
            .unwrap_or_else(|(code, _)| format!("Error {code}"));
    }
    trace_value(&variable.value)
}

fn trace_value(value: &Value) -> String {
    let preview = match value {
        Value::Empty => return "Empty".into(),
        Value::Text(text) => text.chars().take(MAX_TRACE_TEXT + 1).collect::<Vec<_>>(),
        Value::Utf16(_) | Value::ByteString(_) => char::decode_utf16(value.utf16().iter().copied())
            .take(MAX_TRACE_TEXT + 1)
            .map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
        _ => return value.text(),
    };
    let mut quoted = String::from("\"");
    for &character in preview.iter().take(MAX_TRACE_TEXT) {
        quoted.extend(character.escape_debug());
    }
    if preview.len() > MAX_TRACE_TEXT {
        quoted.push('…');
    }
    quoted.push('"');
    quoted
}

/// An Automation class supplied by the host after it resolves a project reference.
#[derive(Clone)]
pub struct AutomationClass {
    pub name: String,
    pub program_id: String,
    pub object_type: String,
}

/// One loaded standard module. Module-scope variables survive separate invocations.
pub struct Session {
    module: Module,
    project_name: Option<String>,
    host_project_entries: bool,
    hijri_calendar: Option<bool>,
    random_seed: Option<u32>,
    globals: Slots,
    statics: BTreeMap<(String, Option<PropertyKind>), Slots>,
    input_files: BTreeMap<i16, OpenInputFile>,
    directory_search: Option<std::vec::IntoIter<String>>,
    output_files: BTreeMap<i16, OpenOutputFile>,
    classes: BTreeMap<String, ClassDefinition>,
    default_instances: Slots,
    automation: BTreeMap<String, AutomationClass>,
    objects: Vec<Weak<ClassInstance>>,
    open_forms: Vec<ClassObject>,
    user_forms_collection: Option<ClassObject>,
    err_object: Option<ClassObject>,
    finalizers: Vec<ClassObject>,
    identity: Rc<()>,
    tracing: bool,
    trace: Option<ExecutionTrace>,
}

struct OpenInputFile {
    path: String,
    input: SequentialInput,
    mode: OpenFileMode,
}

const MAX_FILE_OUTPUT: u32 = 16 * 1024 * 1024;

struct OpenOutputFile {
    path: String,
    writer: std::fs::File,
    mode: OpenFileMode,
    readable: bool,
    position: u32,
    count: u32,
    width: usize,
    column: usize,
}

#[derive(Clone, Copy)]
enum OpenFileMode {
    Sequential,
    Output,
    Append,
    Binary,
    Random(u32),
}

impl OpenFileMode {
    fn mode_number(self) -> i32 {
        match self {
            Self::Sequential => 1,
            Self::Output => 2,
            Self::Random(_) => 4,
            Self::Append => 8,
            Self::Binary => 32,
        }
    }

    fn offset_for(self, position: u32) -> u64 {
        let byte = u64::from(position - 1);
        if let Self::Random(length) = self {
            byte * u64::from(length)
        } else {
            byte
        }
    }

    fn loc(self, offset: u64) -> u64 {
        match self {
            Self::Sequential | Self::Output | Self::Append => offset / 128,
            Self::Random(length) => offset.div_ceil(u64::from(length)),
            Self::Binary => offset,
        }
    }

    fn seek(self, offset: u64) -> u64 {
        match self {
            Self::Random(length) => offset / u64::from(length) + 1,
            _ => offset.saturating_add(1),
        }
    }

    fn sequential_output(self) -> bool {
        matches!(self, Self::Output | Self::Append)
    }
}

#[derive(Clone)]
struct ClassDefinition {
    name: Rc<str>,
    module: Module,
}

/// Reference to a class instance in a single loaded VBA project.
#[derive(Clone)]
pub struct ClassObject(Rc<ClassInstance>, Option<InterfaceView>);

#[derive(Clone)]
struct InterfaceView {
    name: String,
    module: Rc<ModuleCode>,
}

impl InterfaceView {
    fn implementation(&self, name: &str) -> String {
        let interface = self.name.rsplit('.').next().unwrap_or(&self.name);
        format!("{interface}_{name}")
    }

    fn exposes_field(&self, name: &str) -> bool {
        self.module.declarations.iter().any(|field| field.public && field.name == name && field.constant.is_none())
    }
}

struct CollectionEntry {
    key: Option<Value>,
    value: Value,
}

enum EventSink {
    Module(usize),
    Class(Weak<ClassInstance>),
}

#[derive(Clone, Copy)]
enum EventArguments<'a> {
    Vba(&'a [Parameter], &'a Slots),
    Host {
        values: &'a [Value],
        writable: Option<(usize, &'a Rc<RefCell<Variable>>)>,
    },
}

struct EventConnection {
    order: u64,
    sink: EventSink,
    field: String,
    handler: String,
}

struct ClassInstance {
    class_name: String,
    type_name: Rc<str>,
    module: Module,
    fields: RefCell<Slots>,
    collection: Option<RefCell<Vec<CollectionEntry>>>,
    dictionary: Option<RefCell<dictionary::Dictionary>>,
    regexp: Option<regexp::Object>,
    form_state: Option<std::cell::Cell<user_forms::State>>,
    form_load_order: std::cell::Cell<u64>,
    form_host_lifetime: RefCell<Option<std::sync::Arc<()>>>,
    user_forms_collection: bool,
    err_object: bool,
    statics: RefCell<BTreeMap<(String, Option<PropertyKind>), Slots>>,
    owner: Rc<()>,
}

enum BuiltinObject {
    Collection,
    Dictionary,
    RegExp(regexp::Object),
    UserForms,
    ErrObject,
}

impl ClassObject {
    pub fn class_name(&self) -> &str {
        &self.0.class_name
    }

    fn supports_interface(&self, name: &str) -> bool {
        self.class_name() == name || self.0.module.code.implements.contains_key(name)
            || self.0.form_state.is_some() && matches!(name, "userform" | "msforms.userform")
    }
}

impl fmt::Debug for ClassObject {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ClassObject")
            .field(&self.class_name())
            .finish()
    }
}

impl PartialEq for ClassObject {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.clear_objects();
    }
}

impl Session {
    /// Whether this module or any loaded class can subscribe to the given host type.
    pub fn may_handle_connection_point(&self, class: &str) -> bool {
        let accepts = |module: &ModuleCode| module.declarations.iter().any(|declaration| {
            declaration.with_events && matches!(&declaration.kind, Type::Class(name)
                if name.eq_ignore_ascii_case(class)
                    || crate::syntax::host_type(name).is_some_and(|host| host.eq_ignore_ascii_case(class)))
        });
        accepts(&self.module.code) || self.classes.values().any(|class| accepts(&class.module.code))
    }

    fn clear_objects(&mut self) {
        self.open_forms.clear();
        self.user_forms_collection.take();
        self.err_object.take();
        for instance in self.objects.iter().filter_map(Weak::upgrade) {
            instance.form_host_lifetime.borrow_mut().take();
            instance.fields.borrow_mut().clear();
            instance.statics.borrow_mut().clear();
            if let Some(items) = &instance.collection {
                items.borrow_mut().clear();
            }
            if let Some(dictionary) = &instance.dictionary {
                dictionary.borrow_mut().clear();
            }
        }
        self.objects.clear();
        self.finalizers.clear();
        for binding in self.default_instances.values() {
            binding.slot.borrow_mut().value = Value::Nothing;
        }
    }

    fn reset_after_end(&mut self) {
        self.clear_objects();
        self.statics.clear();
        self.input_files.clear();
        self.directory_search = None;
        self.output_files.clear();
        self.identity = Rc::new(());
        self.globals = self
            .module
            .code
            .declarations
            .iter()
            .map(|declaration| {
                (
                    declaration.name.clone(),
                    declaration_slot(declaration).into(),
                )
            })
            .collect();
    }
}

impl Module {
    /// Check this module's declared types in the project's class and reference namespace.
    pub fn validate_declarations(&self, available_types: &[String]) -> Result<(), SourceError> {
        let types: BTreeSet<_> = available_types
            .iter()
            .map(|name| name.to_lowercase())
            .collect();
        check_class_types(&self.code, &|name| types.contains(name) || self.designer_types.contains(name))?;
        let mut globals = BTreeSet::new();
        for declaration in &self.code.declarations {
            if !globals.insert(&declaration.name) {
                return Err(SourceError {
                    range: declaration.range,
                    message: format!("Duplicate declaration {}", declaration.name),
                });
            }
        }
        for procedure in &self.code.procedures {
            let mut names = BTreeSet::new();
            if procedure.returns.is_some() {
                names.insert(procedure.name.clone());
            }
            let mut insert = |declaration: &Declaration| {
                if names.insert(declaration.name.clone()) {
                    Ok(())
                } else {
                    Err(SourceError {
                        range: declaration.range,
                        message: format!("Duplicate declaration {}", declaration.name),
                    })
                }
            };
            for declaration in procedure
                .parameters
                .iter()
                .map(|parameter| &parameter.declaration)
                .chain(procedure.param_array.iter())
            {
                insert(declaration)?;
            }
            visit_locals(&procedure.body, &mut |declaration, _, _| {
                insert(declaration)
            })?;
        }
        Ok(())
    }

    pub fn load(&self) -> Result<Session, RuntimeError> {
        self.load_with_classes(&[])
    }

    /// Load a standard module and the separately parsed class modules available to it.
    pub fn load_with_classes(&self, classes: &[(&str, Module)]) -> Result<Session, RuntimeError> {
        self.load_with_bindings(classes, &[])
    }

    /// Automation bindings are ordered by reference priority, highest first.
    pub fn load_with_bindings(
        &self,
        classes: &[(&str, Module)],
        bindings: &[AutomationClass],
    ) -> Result<Session, RuntimeError> {
        let mut class_map = BTreeMap::new();
        for (name, class) in classes {
            if let Some(member) = class.code.procedures.iter().find(|member| {
                member.external.is_some() && !member.private
            }) {
                return Err(RuntimeError::new(35, Some(member.return_range),
                    "Declare statements in a class module must be Private"));
            }
            let definition = ClassDefinition {
                name: Rc::from(*name),
                module: class.clone(),
            };
            if class_map.insert(name.to_lowercase(), definition).is_some() {
                return Err(RuntimeError::new(
                    35,
                    None,
                    format!("Duplicate VBA class {name}"),
                ));
            }
        }
        let mut automation = BTreeMap::new();
        for class in bindings {
            let name = class.name.to_lowercase();
            if !class_map.contains_key(&name) {
                automation.entry(name).or_insert_with(|| class.clone());
            }
        }
        let has_class = |name: &str| class_map.contains_key(name) || automation.contains_key(name) || self.designer_types.contains(name);
        let type_error =
            |error: SourceError| RuntimeError::new(35, Some(error.range), error.message);
        let resolve_class = |name: &str| {
            class_map
                .get(name)
                .map(|definition| definition.module.code.as_ref())
        };
        for module in std::iter::once(self.code.as_ref())
            .chain(class_map.values().map(|class| class.module.code.as_ref()))
        {
            check_class_types(module, &has_class).map_err(type_error)?;
            module
                .check_linked_type_of(resolve_class, |_| None, std::iter::empty())
                .map_err(type_error)?;
            module.check_linked_interfaces(resolve_class, true).map_err(type_error)?;
            module.check_linked_events(resolve_class).map_err(type_error)?;
        }
        let mut globals = Slots::new();
        for declaration in &self.code.declarations {
            declare(&mut globals, declaration)?;
        }
        let default_instances = class_map
            .iter()
            .filter(|(_, class)| class.module.code.predeclared_id || class.module.user_form)
            .map(|(name, _)| {
                let slot = new_slot(Type::Class(name.clone()), Value::Nothing);
                {
                    let mut slot = slot.borrow_mut();
                    slot.auto_new = true;
                    slot.read_only = true;
                }
                (name.clone(), Binding::from(slot))
            })
            .collect();
        Ok(Session {
            module: self.clone(),
            project_name: self.code.name.as_ref().map(|name| name.to_lowercase()),
            host_project_entries: false,
            hijri_calendar: None,
            random_seed: None,
            globals,
            statics: BTreeMap::new(),
            input_files: BTreeMap::new(),
            directory_search: None,
            output_files: BTreeMap::new(),
            classes: class_map,
            default_instances,
            automation,
            objects: Vec::new(),
            open_forms: Vec::new(),
            user_forms_collection: None,
            err_object: None,
            finalizers: Vec::new(),
            identity: Rc::new(()),
            tracing: false,
            trace: None,
        })
    }
}

impl Session {
    /// Set the name recorded in the source project's module directory.
    pub fn set_project_name(&mut self, name: &str) {
        self.project_name = Some(name.to_lowercase());
    }

    /// Expose public parameterless Subs from this standard module to host entry dispatch.
    pub fn allow_host_project_entries(&mut self) {
        self.host_project_entries = true;
    }

    pub fn set_tracing(&mut self, enabled: bool) {
        self.tracing = enabled;
        self.trace = None;
    }

    pub fn execution_trace(&self) -> Option<&ExecutionTrace> {
        self.trace.as_ref()
    }

    /// Move the trace from the last invocation to its UI owner.
    pub fn take_execution_trace(&mut self) -> Option<ExecutionTrace> {
        self.trace.take()
    }

    /// Names exposed to worksheet formulas by an enabled standard module.
    pub fn worksheet_functions(&self) -> impl Iterator<Item = &str> {
        self.module.code.procedures.iter()
            .filter(|p| self.host_project_entries && !self.module.code.private_module
                && !p.private && p.external.is_none() && p.property.is_none() && p.returns.is_some())
            .map(|p| p.name.as_str())
    }

    pub fn has_procedure(&self, name: &str) -> bool {
        self.module
            .code
            .procedures
            .iter()
            .any(|procedure| {
                procedure.external.is_none() && procedure.matches_name(name) && procedure.property.is_none()
            })
    }

    /// Whether an external Application.Run caller can invoke this module member.
    pub fn has_public_callable(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        !self.module.code.private_module && self.module.code.procedures.iter().any(|procedure| {
            !procedure.private && procedure.property.is_none() && procedure.matches_name(&name)
        })
    }

    pub fn has_public_parameterless_sub(&self, name: &str) -> bool {
        self.parameterless_sub_index(name)
            .is_some_and(|index| !self.module.code.procedures[index].private)
    }

    fn parameterless_sub_index(&self, name: &str) -> Option<usize> {
        self.module.code.procedures.iter().position(|procedure| {
            procedure.matches_name(name)
                && procedure.external.is_none()
                && procedure.returns.is_none()
                && procedure.property.is_none()
                && procedure.parameters.is_empty()
                && procedure.param_array.is_none()
        })
    }

    pub fn invoke(
        &mut self,
        procedure: &str,
        arguments: &[Value],
    ) -> Result<Evaluation, RuntimeError> {
        self.invoke_with_host(procedure, arguments, &mut NoHost)
    }

    pub fn invoke_with_host(
        &mut self,
        procedure: &str,
        arguments: &[Value],
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        let arguments = arguments.iter().cloned().map(Argument::Value).collect();
        self.execute(procedure, arguments, host)
    }

    pub fn invoke_in_out_with_host(
        &mut self,
        procedure: &str,
        arguments: &mut [Value],
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        let slots = in_out_slots(arguments);
        let result = self.execute(
            procedure,
            slots
                .iter()
                .cloned()
                .map(Binding::from)
                .map(Argument::Variable)
                .collect(),
            host,
        );
        for (argument, slot) in arguments.iter_mut().zip(slots) {
            *argument = slot.borrow().read();
        }
        result
    }

    fn execute(
        &mut self,
        procedure: &str,
        arguments: Vec<Argument>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        Self::run(
            vec![self],
            BTreeMap::new(),
            BTreeMap::new(),
            0,
            RunEntry::Procedure(procedure, arguments),
            host,
        )
    }

    /// Invoke a macro with access to its project's other standard modules.
    pub fn invoke_with_project(
        &mut self,
        procedure: &str,
        arguments: &[Value],
        modules: &mut BTreeMap<String, Session>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        let mut sessions = vec![self];
        let mut project = BTreeMap::new();
        if let Some(name) = &sessions[0].project_name {
            project.insert(name.clone(), 0);
        }
        for (name, session) in modules {
            if project
                .insert(name.to_lowercase(), sessions.len())
                .is_some()
            {
                return Err(RuntimeError::new(35, None, "Duplicate VBA module name"));
            }
            sessions.push(session);
        }
        Self::run(
            sessions,
            BTreeMap::new(),
            project,
            0,
            RunEntry::Procedure(procedure, arguments.iter().cloned().map(Argument::Value).collect()),
            host,
        )
    }

    /// Dispatch the host's pending events across loaded modules in one execution budget.
    pub fn dispatch_routed_with_host(
        sessions: BTreeMap<u64, &mut Session>,
        entry: Option<(u64, &str, &mut [Value])>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        Self::dispatch_routed_with_project(sessions, entry, &mut BTreeMap::new(), host)
    }

    pub fn dispatch_routed_with_project<'a>(
        sessions: BTreeMap<u64, &'a mut Session>,
        entry: Option<(u64, &str, &mut [Value])>,
        modules: &'a mut BTreeMap<String, Session>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        Self::dispatch_project(sessions, entry, modules, host)
    }

    /// Discard project state after the host has accepted workbook closure.
    pub fn unload_project<'a>(
        sessions: BTreeMap<u64, &'a mut Session>,
        modules: &'a mut BTreeMap<String, Session>,
        host: &mut dyn Host,
    ) -> Evaluation {
        for session in sessions.into_values().chain(modules.values_mut()) {
            session.reset_after_end();
        }
        host.end_project();
        Evaluation { value: Value::Empty, immediate_output: Vec::new(), ended: false }
    }

    fn dispatch_project<'a>(
        sessions: BTreeMap<u64, &'a mut Session>,
        entry: Option<(u64, &str, &mut [Value])>,
        modules: &'a mut BTreeMap<String, Session>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        let (routes, mut sessions): (BTreeMap<_, _>, Vec<_>) = sessions
            .into_iter()
            .enumerate()
            .map(|(index, (route, session))| ((route, index), session))
            .unzip();
        if sessions.is_empty() && modules.is_empty() {
            return Ok(Evaluation {
                value: Value::Empty,
                immediate_output: Vec::new(),
                ended: false,
            });
        }
        let mut project = BTreeMap::new();
        if let Some((route, _, _)) = &entry
            && let Some(&index) = routes.get(route)
            && let Some(name) = &sessions[index].project_name
        {
            project.insert(name.clone(), index);
        }
        for (name, session) in modules {
            if project
                .insert(name.to_lowercase(), sessions.len())
                .is_some()
            {
                return Err(RuntimeError::new(35, None, "Duplicate VBA module name"));
            }
            sessions.push(session);
        }
        match entry {
            Some((route, procedure, arguments)) => {
                let active = routes.get(&route).copied().ok_or_else(|| {
                    RuntimeError::new(35, None, "The VBA entry module is unavailable")
                })?;
                let slots = in_out_slots(arguments);
                let result = Self::run(
                    sessions,
                    routes,
                    project,
                    active,
                    RunEntry::Procedure(procedure, slots
                        .iter()
                        .cloned()
                        .map(Binding::from)
                        .map(Argument::Variable)
                        .collect()),
                    host,
                );
                for (argument, slot) in arguments.iter_mut().zip(slots) {
                    *argument = slot.borrow().read();
                }
                result
            }
            None => Self::run(sessions, routes, project, 0, RunEntry::PendingEvents, host),
        }
    }

    fn run(
        sessions: Vec<&mut Session>,
        routes: BTreeMap<u64, usize>,
        project: BTreeMap<String, usize>,
        active: usize,
        entry: RunEntry<'_>,
        host: &mut dyn Host,
    ) -> Result<Evaluation, RuntimeError> {
        if !project.is_empty() {
            let standards = |name: &str| project.get(name).map(|&index| sessions[index].module.code.as_ref());
            let project_modules = project.values().map(|&index| sessions[index].module.code.as_ref());
            for session in &sessions {
                let classes = |name: &str| session.classes.get(name).map(|c| c.module.code.as_ref());
                for module in std::iter::once(&session.module)
                    .chain(session.classes.values().map(|class| &class.module))
                {
                    module.code.check_linked_type_of(classes, standards, project_modules.clone())
                        .map_err(|e| RuntimeError::new(35, Some(e.range), e.message))?;
                }
            }
        }
        let tracing = sessions[active].tracing;
        let requested_locale = host.comparison_locale();
        let locale = crate::collation::system_locale(requested_locale);
        let mut regional = if requested_locale.is_some() {
            crate::regional::Regional::from_locale(locale.as_ref())
        } else {
            crate::regional::Regional::from_system_locale(locale.as_ref())
        };
        regional.set_hijri(
            sessions[active]
                .hijri_calendar
                .or_else(|| sessions.iter().find_map(|session| session.hijri_calendar))
                .unwrap_or(false),
        );
        let collator = crate::collation::system_collator(locale);
        let random_seed = sessions[active]
            .random_seed
            .or_else(|| sessions.iter().find_map(|session| session.random_seed))
            .unwrap_or(0x5_0000);
        let (debugging, debug_step) = match host.debugger() {
            Some(debugger) if debugger.start_paused() => (true, DebugStep::Into),
            Some(_) => (true, DebugStep::Continue),
            None => (false, DebugStep::Continue),
        };
        let finalizer_sessions = sessions
            .iter()
            .enumerate()
            .filter_map(|(index, session)| (!session.finalizers.is_empty()).then_some(index))
            .collect();
        let mut run = Run {
            modal_form: None,
            debugging,
            debug_step,
            debug_stack: Vec::new(),
            debug_frame_slots: Vec::new(),
            debug_frame: 0,
            next_debug_frame: 0,
            debug_watch: None,
            debug_aborted: false,
            ended: false,
            sessions,
            routes,
            project,
            active,
            current: None,
            finalizing: false,
            finalizer_sessions,
            host,
            collator,
            regional,
            random_seed,
            remaining: STATEMENT_BUDGET,
            output: crate::immediate_output::ImmediateOutput::default(),
            file_output_bytes: 0,
            range: None,
            depth: 0,
            with_objects: Vec::new(),
            auto_initializing: BTreeSet::new(),
            error_handler: ErrorHandler::default(),
            last_error: None,
            last_error_line: 0,
            last_dll_error: 0,
            recorder: tracing.then(Recorder::default),
        };
        let result = match entry {
            RunEntry::Procedure(procedure, arguments) => run.call(&procedure.to_lowercase(), arguments, false)
                .and_then(|value| {
                    run.terminate_unreferenced()?;
                    Ok(value)
                }),
            RunEntry::PendingEvents => run.dispatch_host_events().map(|()| Value::Empty),
        };
        run.sessions[active].trace = run.recorder.take().map(|recorder| recorder.trace);
        if run.random_seed != random_seed {
            for session in &mut run.sessions {
                session.random_seed = Some(run.random_seed);
            }
        }
        if run.ended {
            for session in &mut run.sessions {
                session.reset_after_end();
            }
            run.host.end_project();
            return Ok(Evaluation {
                value: Value::Empty,
                immediate_output: run.output.into_lines(),
                ended: true,
            });
        }
        result.map(|value| Evaluation {
            value,
            immediate_output: run.output.into_lines(),
            ended: false,
        })
    }
}

enum RunEntry<'a> {
    Procedure(&'a str, Vec<Argument>),
    PendingEvents,
}

#[derive(PartialEq, Eq)]
enum Flow {
    Continue,
    ExitLoop(LoopKind),
    ExitProcedure,
    Jump(JumpTarget),
    GoSub(String),
    Return,
    ResumeNext,
    ResumeCurrent,
    ResumeAt(String),
}

fn in_out_slots(arguments: &[Value]) -> Vec<Rc<RefCell<Variable>>> {
    arguments.iter().map(in_out_slot).collect()
}

fn in_out_slot(value: &Value) -> Rc<RefCell<Variable>> {
    let kind = match value {
        Value::Byte(_) => Type::Byte,
        Value::Integer(_) => Type::Integer,
        Value::Long(_) => Type::Long,
        Value::LongLong(_) => Type::LongLong,
        Value::Single(_) => Type::Single,
        Value::Double(_) => Type::Double,
        Value::Date(_) => Type::Date,
        Value::Currency(_) => Type::Currency,
        Value::Boolean(_) => Type::Boolean,
        Value::Text(_) => Type::String,
        _ => Type::Variant,
    };
    new_slot(kind, value.clone())
}

enum Argument {
    Value(Value),
    Variable(Binding),
    Field(Rc<RefCell<Variable>>, ClassObject),
    Element {
        owner: Rc<RefCell<Variable>>,
        receiver: Option<ClassObject>,
        indexes: Vec<i32>,
        kind: Type,
        value: Value,
    },
    Omitted,
    Unmapped,
    Named(String, Box<Argument>),
}

impl Argument {
    fn declared_type(&self) -> Option<Type> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        match self {
            Self::Variable(binding) => Some(binding.declared_kind()),
            Self::Field(slot, _) => Some(slot.borrow().kind.clone()),
            Self::Element { kind, .. } => Some(kind.clone()),
            _ => None,
        }
    }
}

enum Intrinsic {
    Abs,
    Sgn,
    IIf,
    Choose,
    Switch,
    Partition,
    CallByName,
    CreateObject,
    GetObject,
    ProgramSettings(ProgramSettingOperation),
    Command,
    Environ,
    Array,
    IsArray,
    IsError,
    CVErr,
    Split,
    Join,
    Filter,
    InStr,
    InStrB,
    InStrRev,
    Replace,
    StrComp,
    StrConv,
    StrReverse,
    LowerCase,
    UpperCase,
    Bound { upper: bool },
    Convert(Type),
    CDec,
    Rgb,
    Rnd,
    Round,
    QbColor,
    MacId,
    RadixString { octal: bool },
    Str,
    Val,
    ErrorText,
    ErrorLine,
    FreeFile,
    Eof,
    Lof,
    FileLen,
    FileCopy,
    FileAttr,
    FileDateTime,
    GetAttr,
    Dir,
    Loc,
    Seek,
    Input { bytes: bool },
    InputBox,
    MsgBox,
    Clock(ClockFunction),
    DateSerial,
    TimeSerial,
    DateAdd,
    DateDiff,
    CalendarPart,
    Weekday,
    WeekdayName,
    MonthName,
    Format { string_result: bool },
    FormatDateTime,
    FormatCurrency,
    FormatNumber,
    FormatPercent,
    DateValue,
    TimeValue,
    DatePart(crate::date::Component),
    IsDate,
    IsNumeric,
    IsEmpty,
    IsNull,
    IsMissing,
    IsObject,
    TypeName,
    VarType,
    LTrim,
    RTrim,
    Trim,
    Left,
    Right,
    Mid,
    Len,
    LenB,
    Int,
    Fix,
    AscW,
    ChrW,
    AscB,
    ChrB,
    Asc,
    Chr,
    RepeatCharacter,
    Space,
    Math(MathFunction),
    Annuity(crate::financial::Annuity),
    PaymentPortion { principal: bool },
    Depreciation { sum_of_years: bool },
    DecliningBalance,
    NetPresentValue,
    ModifiedInternalRate,
    InternalRate,
    AnnuityRate,
}

#[derive(Clone, Copy)]
enum ClockFunction {
    Date,
    DateText,
    Time,
    TimeText,
    Now,
    Timer,
}

#[derive(Clone, Copy)]
enum MathFunction {
    Atn,
    Cos,
    Exp,
    Log,
    Sin,
    Sqr,
    Tan,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VbaModule {
    Strings,
    DateTime,
    Conversion,
    FileSystem,
    Financial,
    Information,
    Interaction,
    Math,
}

impl VbaModule {
    fn named(name: &str) -> Option<Self> {
        match name {
            "strings" => Some(Self::Strings),
            "datetime" => Some(Self::DateTime),
            "conversion" => Some(Self::Conversion),
            "filesystem" => Some(Self::FileSystem),
            "financial" => Some(Self::Financial),
            "information" => Some(Self::Information),
            "interaction" => Some(Self::Interaction),
            "math" => Some(Self::Math),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Strings => "Strings",
            Self::DateTime => "DateTime",
            Self::Conversion => "Conversion",
            Self::FileSystem => "FileSystem",
            Self::Financial => "Financial",
            Self::Information => "Information",
            Self::Interaction => "Interaction",
            Self::Math => "Math",
        }
    }

    fn intrinsic(self, name: &str) -> Option<Intrinsic> {
        use Intrinsic::*;
        let intrinsic = Intrinsic::resolve(name)?;
        let member = match self {
            Self::Strings => intrinsic.in_strings_module(),
            Self::DateTime => matches!(
                intrinsic,
                Clock(_)
                    | DateSerial
                    | TimeSerial
                    | DateAdd
                    | DateDiff
                    | CalendarPart
                    | Weekday
                    | DateValue
                    | TimeValue
                    | DatePart(_)
            ),
            Self::Conversion => matches!(
                intrinsic,
                Convert(_) | CDec | CVErr | ErrorText | Fix | Int | RadixString { .. } | Str | Val
            ),
            Self::FileSystem => matches!(
                intrinsic,
                Eof | FileAttr | FileCopy | FileDateTime | FileLen | GetAttr | Dir | FreeFile | Loc | Lof | Seek
            ),
            Self::Financial => matches!(
                intrinsic,
                Annuity(_)
                    | PaymentPortion { .. }
                    | Depreciation { .. }
                    | DecliningBalance
                    | NetPresentValue
                    | ModifiedInternalRate
                    | InternalRate
                    | AnnuityRate
            ),
            Self::Information => matches!(
                intrinsic,
                IsArray
                    | IsDate
                    | IsEmpty
                    | IsError
                    | IsMissing
                    | IsNull
                    | IsNumeric
                    | IsObject
                    | QbColor
                    | Rgb
                    | TypeName
                    | VarType
            ),
            Self::Interaction => matches!(
                intrinsic,
                CallByName
                    | Choose
                    | Command
                    | Environ
                    | CreateObject
                    | GetObject
                    | ProgramSettings(_)
                    | IIf
                    | InputBox
                    | MsgBox
                    | Partition
                    | Switch
            ),
            Self::Math => matches!(intrinsic, Abs | Math(_) | Rnd | Round | Sgn),
        };
        member.then_some(intrinsic)
    }
}

#[derive(Clone, Copy)]
enum ProgramSettingOperation {
    Get,
    GetAll,
    Save,
    Delete,
}

impl Intrinsic {
    fn in_strings_module(&self) -> bool {
        matches!(
            self,
            Self::Split
                | Self::Join
                | Self::Filter
                | Self::InStr
                | Self::InStrB
                | Self::InStrRev
                | Self::Replace
                | Self::StrComp
                | Self::StrConv
                | Self::StrReverse
                | Self::MonthName
                | Self::WeekdayName
                | Self::LowerCase
                | Self::UpperCase
                | Self::Format { .. }
                | Self::FormatDateTime
                | Self::FormatCurrency
                | Self::FormatNumber
                | Self::FormatPercent
                | Self::LTrim
                | Self::RTrim
                | Self::Trim
                | Self::Left
                | Self::Right
                | Self::Mid
                | Self::Len
                | Self::LenB
                | Self::AscW
                | Self::ChrW
                | Self::AscB
                | Self::ChrB
                | Self::Asc
                | Self::Chr
                | Self::RepeatCharacter
                | Self::Space
        )
    }

    fn declared_result(name: &str) -> Option<Type> {
        Some(match Self::resolve(name)? {
            Self::Convert(_) if name == "cvdate" => Type::Variant,
            Self::Convert(target) => target,
            Self::MacId => Type::Long,
            Self::FreeFile | Self::GetAttr => Type::Integer,
            Self::Eof => Type::Boolean,
            Self::Lof | Self::FileLen | Self::FileAttr | Self::Loc | Self::Seek | Self::MsgBox => {
                Type::Long
            }
            Self::Dir
            | Self::Input { .. }
            | Self::InputBox
            | Self::Clock(ClockFunction::DateText | ClockFunction::TimeText) => Type::String,
            Self::CreateObject | Self::GetObject => Type::Object,
            Self::ProgramSettings(ProgramSettingOperation::Get) => Type::String,
            Self::Command | Self::Environ if name.ends_with('$') => Type::String,
            Self::Rnd | Self::Clock(ClockFunction::Timer) => Type::Single,
            Self::Clock(_) => Type::Variant,
            Self::Math(_) => Type::Double,
            Self::Annuity(_)
            | Self::PaymentPortion { .. }
            | Self::Depreciation { .. }
            | Self::DecliningBalance
            | Self::NetPresentValue
            | Self::ModifiedInternalRate
            | Self::InternalRate
            | Self::AnnuityRate => Type::Double,
            Self::CDec
            | Self::CVErr
            | Self::Abs
            | Self::Int
            | Self::Fix
            | Self::Sgn
            | Self::Len
            | Self::LenB
            | Self::IIf
            | Self::Choose
            | Self::Switch
            | Self::Partition
            | Self::CallByName
            | Self::Command
            | Self::Environ
            | Self::Array
            | Self::Round
            | Self::InStr
            | Self::InStrB
            | Self::StrComp
            | Self::StrConv
            | Self::DateSerial
            | Self::TimeSerial
            | Self::DateAdd
            | Self::DateDiff
            | Self::FileDateTime
            | Self::CalendarPart
            | Self::Weekday
            | Self::DateValue
            | Self::TimeValue
            | Self::DatePart(_) => Type::Variant,
            Self::Format { string_result } => {
                if string_result {
                    Type::String
                } else {
                    Type::Variant
                }
            }
            Self::Left
            | Self::Right
            | Self::Mid
            | Self::LTrim
            | Self::RTrim
            | Self::Trim
            | Self::ErrorText
            | Self::RadixString { .. }
            | Self::Chr
            | Self::ChrW
            | Self::ChrB
            | Self::LowerCase
            | Self::UpperCase
            | Self::RepeatCharacter
            | Self::Space
            | Self::Str => {
                if name.ends_with('$') {
                    Type::String
                } else {
                    Type::Variant
                }
            }
            _ => return None,
        })
    }

    fn bare_declared_result(name: &str) -> Option<Type> {
        match Self::resolve(name)? {
            Self::Clock(_) | Self::Rnd | Self::FreeFile | Self::ErrorText | Self::Command => {
                Self::declared_result(name)
            }
            _ => None,
        }
    }

    fn unary_parameter(&self) -> Option<&'static str> {
        use crate::date::Component;
        Some(match self {
            Self::IsArray | Self::TypeName | Self::VarType => "varname",
            Self::IsMissing => "argname",
            Self::IsObject => "identifier",
            Self::IsEmpty
            | Self::IsNull
            | Self::IsError
            | Self::IsDate
            | Self::IsNumeric
            | Self::StrReverse
            | Self::Convert(_)
            | Self::CDec
            | Self::Len
            | Self::LenB => "expression",
            Self::Abs
            | Self::Sgn
            | Self::Math(_)
            | Self::RadixString { .. }
            | Self::Str
            | Self::Int
            | Self::Fix
            | Self::Space => "number",
            Self::LowerCase
            | Self::UpperCase
            | Self::Asc
            | Self::AscW
            | Self::AscB
            | Self::Val
            | Self::LTrim
            | Self::RTrim
            | Self::Trim => "string",
            Self::Chr | Self::ChrW | Self::ChrB => "charcode",
            Self::CVErr => "errornumber",
            Self::MacId => "constant",
            Self::Eof | Self::Lof | Self::Loc | Self::Seek => "filenumber",
            Self::FileLen | Self::FileDateTime | Self::GetAttr => "pathname",
            Self::DateValue
            | Self::DatePart(Component::Year | Component::Month | Component::Day) => "date",
            Self::TimeValue
            | Self::DatePart(Component::Hour | Component::Minute | Component::Second) => "time",
            _ => return None,
        })
    }

    fn resolve(name: &str) -> Option<Self> {
        use crate::financial::Annuity;
        Some(match name {
            "abs" => Self::Abs,
            "rnd" => Self::Rnd,
            "round" => Self::Round,
            "fv" => Self::Annuity(Annuity::FutureValue),
            "pv" => Self::Annuity(Annuity::PresentValue),
            "pmt" => Self::Annuity(Annuity::Payment),
            "ipmt" => Self::PaymentPortion { principal: false },
            "ppmt" => Self::PaymentPortion { principal: true },
            "nper" => Self::Annuity(Annuity::Periods),
            "sln" => Self::Depreciation {
                sum_of_years: false,
            },
            "syd" => Self::Depreciation { sum_of_years: true },
            "ddb" => Self::DecliningBalance,
            "npv" => Self::NetPresentValue,
            "mirr" => Self::ModifiedInternalRate,
            "irr" => Self::InternalRate,
            "rate" => Self::AnnuityRate,
            "sgn" => Self::Sgn,
            "iif" => Self::IIf,
            "choose" => Self::Choose,
            "switch" => Self::Switch,
            "partition" => Self::Partition,
            "callbyname" => Self::CallByName,
            "createobject" => Self::CreateObject,
            "getobject" => Self::GetObject,
            "getsetting" => Self::ProgramSettings(ProgramSettingOperation::Get),
            "getallsettings" => Self::ProgramSettings(ProgramSettingOperation::GetAll),
            "savesetting" => Self::ProgramSettings(ProgramSettingOperation::Save),
            "deletesetting" => Self::ProgramSettings(ProgramSettingOperation::Delete),
            "filecopy" => Self::FileCopy,
            "command" | "command$" => Self::Command,
            "environ" | "environ$" => Self::Environ,
            "array" => Self::Array,
            "isarray" => Self::IsArray,
            "iserror" => Self::IsError,
            "cverr" => Self::CVErr,
            "split" => Self::Split,
            "join" => Self::Join,
            "filter" => Self::Filter,
            "instr" => Self::InStr,
            "instrb" => Self::InStrB,
            "instrrev" => Self::InStrRev,
            "replace" => Self::Replace,
            "strcomp" => Self::StrComp,
            "strconv" | "vba.strconv" => Self::StrConv,
            "lcase" | "lcase$" => Self::LowerCase,
            "strreverse" => Self::StrReverse,
            "date" => Self::Clock(ClockFunction::Date),
            "date$" => Self::Clock(ClockFunction::DateText),
            "time" => Self::Clock(ClockFunction::Time),
            "time$" => Self::Clock(ClockFunction::TimeText),
            "now" => Self::Clock(ClockFunction::Now),
            "timer" => Self::Clock(ClockFunction::Timer),
            "ucase" | "ucase$" => Self::UpperCase,
            "lbound" => Self::Bound { upper: false },
            "ubound" => Self::Bound { upper: true },
            "cbyte" => Self::Convert(Type::Byte),
            "cint" => Self::Convert(Type::Integer),
            "clng" => Self::Convert(Type::Long),
            "clnglng" if cfg!(target_pointer_width = "64") => Self::Convert(Type::LongLong),
            "clngptr" => Self::Convert(Type::LONG_PTR),
            "csng" => Self::Convert(Type::Single),
            "cdbl" => Self::Convert(Type::Double),
            "ccur" => Self::Convert(Type::Currency),
            "cdate" | "cvdate" => Self::Convert(Type::Date),
            "cdec" => Self::CDec,
            "rgb" => Self::Rgb,
            "qbcolor" => Self::QbColor,
            "macid" => Self::MacId,
            "hex" | "hex$" => Self::RadixString { octal: false },
            "oct" | "oct$" => Self::RadixString { octal: true },
            "str" | "str$" => Self::Str,
            "val" => Self::Val,
            "error" | "error$" => Self::ErrorText,
            "erl" => Self::ErrorLine,
            "freefile" => Self::FreeFile,
            "eof" => Self::Eof,
            "lof" => Self::Lof,
            "filelen" => Self::FileLen,
            "fileattr" => Self::FileAttr,
            "filedatetime" => Self::FileDateTime,
            "getattr" => Self::GetAttr,
            "dir" | "dir$" => Self::Dir,
            "loc" => Self::Loc,
            "seek" => Self::Seek,
            "input" | "input$" => Self::Input { bytes: false },
            "inputb" | "inputb$" => Self::Input { bytes: true },
            "inputbox" => Self::InputBox,
            "msgbox" => Self::MsgBox,
            "dateserial" => Self::DateSerial,
            "timeserial" => Self::TimeSerial,
            "dateadd" => Self::DateAdd,
            "datediff" => Self::DateDiff,
            "datepart" => Self::CalendarPart,
            "weekday" => Self::Weekday,
            "weekdayname" => Self::WeekdayName,
            "monthname" => Self::MonthName,
            "format" | "vba.format" => Self::Format {
                string_result: false,
            },
            "format$" | "vba.format$" => Self::Format {
                string_result: true,
            },
            "formatdatetime" => Self::FormatDateTime,
            "formatcurrency" => Self::FormatCurrency,
            "formatnumber" => Self::FormatNumber,
            "formatpercent" => Self::FormatPercent,
            "datevalue" => Self::DateValue,
            "timevalue" => Self::TimeValue,
            "year" => Self::DatePart(crate::date::Component::Year),
            "month" => Self::DatePart(crate::date::Component::Month),
            "day" => Self::DatePart(crate::date::Component::Day),
            "hour" => Self::DatePart(crate::date::Component::Hour),
            "minute" => Self::DatePart(crate::date::Component::Minute),
            "second" => Self::DatePart(crate::date::Component::Second),
            "isdate" => Self::IsDate,
            "isnumeric" => Self::IsNumeric,
            "cvar" => Self::Convert(Type::Variant),
            "cbool" => Self::Convert(Type::Boolean),
            "cstr" => Self::Convert(Type::String),
            "isempty" => Self::IsEmpty,
            "isnull" => Self::IsNull,
            "ismissing" => Self::IsMissing,
            "isobject" => Self::IsObject,
            "typename" => Self::TypeName,
            "vartype" => Self::VarType,
            "ltrim" | "ltrim$" => Self::LTrim,
            "rtrim" | "rtrim$" => Self::RTrim,
            "trim" | "trim$" => Self::Trim,
            "left" | "left$" | "leftb" | "leftb$" => Self::Left,
            "right" | "right$" | "rightb" | "rightb$" => Self::Right,
            "mid" | "mid$" | "midb" | "midb$" => Self::Mid,
            "len" => Self::Len,
            "lenb" => Self::LenB,
            "int" => Self::Int,
            "fix" => Self::Fix,
            "ascw" => Self::AscW,
            "chrw" | "chrw$" => Self::ChrW,
            "ascb" => Self::AscB,
            "chrb" | "chrb$" => Self::ChrB,
            "asc" => Self::Asc,
            "chr" | "chr$" => Self::Chr,
            "string" | "string$" => Self::RepeatCharacter,
            "space" | "space$" => Self::Space,
            "atn" => Self::Math(MathFunction::Atn),
            "cos" => Self::Math(MathFunction::Cos),
            "exp" => Self::Math(MathFunction::Exp),
            "log" => Self::Math(MathFunction::Log),
            "sin" => Self::Math(MathFunction::Sin),
            "sqr" => Self::Math(MathFunction::Sqr),
            "tan" => Self::Math(MathFunction::Tan),
            _ => return None,
        })
    }
}

fn utf16_boundary(text: &str, offset: usize) -> (usize, usize) {
    let mut units = 0;
    for (byte, character) in text.char_indices() {
        if units == offset {
            return (byte, byte);
        }
        units += character.len_utf16();
        if units > offset {
            return (byte, byte + character.len_utf8());
        }
    }
    (text.len(), text.len())
}

fn binary_arithmetic_declared_type(operator: Binary, left: Type, right: Type) -> Option<Type> {
    use Binary::*;
    use Type::*;
    if !matches!(operator, Add | Subtract | Multiply | Divide | Power) {
        return None;
    }
    if matches!(left, Variant) || matches!(right, Variant) {
        return Some(Variant);
    }
    if matches!(operator, Add)
        && matches!(left, String | FixedString(_))
        && matches!(right, String | FixedString(_))
    {
        return Some(String);
    }
    let numeric_kind = |kind| {
        Some(match kind {
            Boolean => Integer,
            String | FixedString(_) => Double,
            Byte | Integer | Long | LongLong | Single | Double | Currency | Date => kind,
            _ => return None,
        })
    };
    let (left, right) = (numeric_kind(left)?, numeric_kind(right)?);
    let has = |kind: Type| left == kind || right == kind;
    let double_override = match operator {
        Power => true,
        Subtract => left == Date && right == Date,
        Divide => !has(Single) || has(Double) || has(Currency) || has(Date),
        Multiply => has(Date) || has(Currency) && (has(Single) || has(Double)),
        _ => false,
    };
    if double_override {
        return Some(Double);
    }
    Some(if has(Date) {
        Date
    } else if has(Currency) {
        Currency
    } else if has(Double) || has(Single) && (has(Long) || has(LongLong)) {
        Double
    } else if has(Single) {
        Single
    } else if has(LongLong) {
        LongLong
    } else if has(Long) {
        Long
    } else if has(Integer) {
        Integer
    } else {
        Byte
    })
}

fn block_labels(statements: &[Statement]) -> BTreeMap<&str, usize> {
    statements
        .iter()
        .enumerate()
        .filter_map(|(index, statement)| {
            if let Instruction::Label(name) = &statement.kind {
                Some((name.as_str(), index))
            } else {
                None
            }
        })
        .collect()
}

#[derive(Default)]
enum ErrorMode {
    #[default]
    Disabled,
    ResumeNext,
    Label(String),
}

#[derive(Default)]
struct ErrorHandler {
    mode: ErrorMode,
    active: bool,
}

enum BlockEntry {
    Start,
    Jump(JumpTarget),
}

#[derive(PartialEq, Eq)]
enum JumpTarget {
    Label(String),
    Statement(usize),
}

impl JumpTarget {
    fn matches(&self, statement: &Statement) -> bool {
        match self {
            Self::Label(label) => {
                matches!(&statement.kind, Instruction::Label(name) if name == label)
            }
            Self::Statement(offset) => statement.range.start == *offset,
        }
    }
}

fn branch_entry<'a>(
    statements: &'a [Statement],
    target: &JumpTarget,
) -> Option<(usize, &'a [Statement])> {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for (index, statement) in statements.iter().enumerate() {
        for branch in crate::syntax::branch_bodies(&statement.kind) {
            if branch.iter().any(|statement| target.matches(statement))
                || branch_entry(branch, target).is_some()
            {
                return Some((index, branch));
            }
        }
    }
    None
}

#[derive(Clone)]
struct ForBounds {
    end: Value,
    step: Value,
    step_variant: bool,
    ascending: bool,
}

struct ForEachState {
    items: Option<Box<dyn Iterator<Item = Value>>>,
    array_owner: Option<Weak<RefCell<Variable>>>,
    /// The collection of the host the items are of, and how many of them were taken.
    host: Option<(ObjectHandle, usize)>,
}

#[derive(Clone)]
struct WithReceiver {
    value: Value,
    declared_type: Option<Type>,
    record: Option<Binding>,
    _receivers: Vec<ClassObject>,
}

type ObjectCopyback = (Rc<RefCell<Variable>>, Rc<RefCell<Variable>>);

struct ProcedureScope {
    variables: Slots,
    field_receivers: Vec<ClassObject>,
    object_copybacks: Vec<ObjectCopyback>,
}

struct ProcedureExecution<'a> {
    name: &'a str,
    statements: &'a [Statement],
    numbered_lines: &'a [(usize, i32)],
    with_base: usize,
    for_bounds: RefCell<BTreeMap<usize, ForBounds>>,
    for_each: RefCell<BTreeMap<usize, ForEachState>>,
    with_receivers: RefCell<BTreeMap<usize, WithReceiver>>,
    gosub_depth: std::cell::Cell<usize>,
}

impl ProcedureExecution<'_> {
    fn numbered_line(&self, offset: usize) -> i32 {
        let end = self
            .numbered_lines
            .partition_point(|&(start, _)| start <= offset);
        self.numbered_lines[..end]
            .last()
            .map_or(0, |&(_, number)| number)
    }

    fn next_statement(&self, statements: &[Statement], line: u32, offset: Option<usize>) -> Option<usize> {
        // limit-ok: statement block nesting capped at 64 in syntax::block_depth
        for statement in statements {
            let selected = offset.map_or(statement.range.line == line, |offset| {
                (statement.range.start..=statement.selection_end).contains(&offset)
            });
            if selected
                && !matches!(
                    statement.kind,
                    Instruction::Declare { .. } | Instruction::Label(_)
                )
            {
                return Some(statement.range.start);
            }
            let statement_start = statement.range.start;
            let initialized = match statement.kind {
                Instruction::For { .. } => self.for_bounds.borrow().contains_key(&statement_start),
                Instruction::ForEach { .. } => self.for_each.borrow().contains_key(&statement_start),
                Instruction::With { .. } => self.with_receivers.borrow().contains_key(&statement_start),
                _ => true,
            };
            if initialized
                && let Some(target) = crate::syntax::branch_bodies(&statement.kind)
                    .find_map(|branch| self.next_statement(branch, line, offset))
            {
                return Some(target);
            }
        }
        None
    }
}

struct Run<'a> {
    modal_form: Option<ClassObject>,
    debugging: bool,
    debug_step: DebugStep,
    debug_stack: Vec<DebugCallFrame>,
    debug_frame_slots: Vec<DebugFrameSlots>,
    debug_frame: u64,
    next_debug_frame: u64,
    debug_watch: Option<ActiveLocalWatch>,
    debug_aborted: bool,
    ended: bool,
    sessions: Vec<&'a mut Session>,
    routes: BTreeMap<u64, usize>,
    project: BTreeMap<String, usize>,
    active: usize,
    current: Option<ClassObject>,
    finalizing: bool,
    finalizer_sessions: BTreeSet<usize>,
    host: &'a mut dyn Host,
    collator: crate::collation::TextCollator,
    regional: crate::regional::Regional,
    random_seed: u32,
    remaining: usize,
    output: crate::immediate_output::ImmediateOutput,
    file_output_bytes: u32,
    range: Option<SourceRange>,
    depth: usize,
    with_objects: Vec<WithReceiver>,
    auto_initializing: BTreeSet<(*const RefCell<Variable>, Vec<i32>)>,
    error_handler: ErrorHandler,
    last_error: Option<RuntimeError>,
    last_error_line: i32,
    last_dll_error: i32,
    recorder: Option<Recorder>,
}

fn input_read_error(error: std::io::Error) -> Fault {
    if error.kind() == std::io::ErrorKind::UnexpectedEof {
        (62, "Input past end of file")
    } else {
        (57, "Device I/O error")
    }
}

enum InputField {
    Empty,
    Quoted(String),
    Unquoted(String),
}

fn input_head(reader: &mut dyn BufRead) -> Result<Option<u8>, Fault> {
    Ok(reader
        .fill_buf()
        .map_err(input_read_error)?
        .first()
        .copied())
}

fn skip_input_spaces(reader: &mut dyn BufRead) -> Result<(), Fault> {
    let mut total = 0;
    loop {
        let spaces = reader
            .fill_buf()
            .map_err(input_read_error)?
            .iter()
            .take_while(|&&byte| matches!(byte, b' ' | b'\t'))
            .count();
        if spaces == 0 {
            return Ok(());
        }
        total += spaces;
        if total > MAX_TEXT_BYTES {
            return Err((14, "VBA input field exceeds the size limit"));
        }
        reader.consume(spaces);
    }
}

fn skip_input_separator(reader: &mut dyn BufRead) -> Result<(), Fault> {
    match input_head(reader)? {
        Some(b'\r') => {
            reader.consume(1);
            if input_head(reader)? == Some(b'\n') {
                reader.consume(1);
            }
        }
        Some(b',' | b'\n') => reader.consume(1),
        _ => {}
    }
    Ok(())
}

fn read_input_field(
    reader: &mut dyn BufRead,
    encoding: &'static encoding_rs::Encoding,
) -> Result<InputField, Fault> {
    skip_input_spaces(reader)?;
    let first = input_head(reader)?.ok_or((62, "Input past end of file"))?;
    if matches!(first, b',' | b'\r' | b'\n') {
        skip_input_separator(reader)?;
        return Ok(InputField::Empty);
    }
    let quoted = first == b'"';
    if quoted {
        reader.consume(1);
    }
    let mut bytes = Vec::new();
    loop {
        let byte = input_head(reader)?.ok_or((62, "Input past end of file"))?;
        if quoted && byte == b'"' {
            reader.consume(1);
            skip_input_spaces(reader)?;
            break;
        }
        if !quoted && matches!(byte, b',' | b'\r' | b'\n') {
            break;
        }
        if bytes.len() == MAX_TEXT_BYTES {
            return Err((14, "VBA string exceeds the execution limit"));
        }
        bytes.push(byte);
        reader.consume(1);
    }
    skip_input_separator(reader)?;
    let (text, _) = encoding.decode_without_bom_handling(&bytes);
    if text.len() > MAX_TEXT_BYTES {
        return Err((14, "VBA string exceeds the execution limit"));
    }
    Ok(if quoted {
        InputField::Quoted(text.into_owned())
    } else {
        InputField::Unquoted(text.into_owned())
    })
}

fn input_field_value(field: InputField, kind: &Type) -> Result<Value, Fault> {
    let text = match field {
        InputField::Empty => return Value::Empty.convert(kind),
        InputField::Quoted(text) => {
            return match kind {
                Type::String | Type::FixedString(_) | Type::Variant => {
                    Value::Text(text).convert(kind)
                }
                _ => Ok(Value::default_for(kind)),
            };
        }
        InputField::Unquoted(text) => text,
    };
    if matches!(kind, Type::String | Type::FixedString(_)) {
        return Value::Text(text).convert(kind);
    }
    let value = text.trim_end();
    if let Some(tag) = value
        .strip_prefix('#')
        .and_then(|tag| tag.strip_suffix('#'))
    {
        let tag = tag.trim();
        if tag.eq_ignore_ascii_case("NULL") {
            return Value::Null.convert(kind);
        }
        if tag.eq_ignore_ascii_case("TRUE") || tag.eq_ignore_ascii_case("FALSE") {
            return Value::Boolean(tag.eq_ignore_ascii_case("TRUE")).convert(kind);
        }
        if let Some((word, number)) = tag.split_once(' ')
            && word.eq_ignore_ascii_case("ERROR")
        {
            let number: u16 = number.trim().parse().map_err(|_| crate::value::MISMATCH)?;
            return Value::Error(number).convert(kind);
        }
        if let Ok(serial) = crate::date::parse(tag) {
            return Value::Date(serial).convert(kind);
        }
    }
    let numeric = value.bytes().any(|byte| byte.is_ascii_digit())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || b".+-eEdD".contains(&byte));
    if *kind == Type::Date || *kind == Type::Boolean && numeric {
        return Err(crate::value::OVERFLOW);
    }
    if !numeric {
        return Ok(match kind {
            Type::Variant => Value::Text(text),
            _ => Value::default_for(kind),
        });
    }
    if *kind == Type::Variant {
        if let Ok(integer) = value.parse::<i16>() {
            return Ok(Value::Integer(integer));
        }
        if let Ok(integer) = value.parse::<i32>() {
            return Ok(Value::Long(integer));
        }
    }
    let target = if *kind == Type::Variant {
        &Type::Double
    } else {
        kind
    };
    Value::Text(value.replace(['d', 'D'], "E")).convert(target)
}

fn read_ansi_input(
    reader: &mut dyn BufRead,
    decoder: &mut encoding_rs::Decoder,
    count: usize,
) -> Result<String, Fault> {
    let mut text = String::with_capacity(count.min(MAX_TEXT_BYTES));
    for _ in 0..count {
        loop {
            let buffer = reader.fill_buf().map_err(input_read_error)?;
            let [byte, ..] = buffer else {
                return Err((62, "Input past end of file"));
            };
            let mut units = [0; 2];
            let (state, read, written) =
                decoder.decode_to_utf16_without_replacement(&[*byte], &mut units, false);
            reader.consume(read);
            if matches!(state, encoding_rs::DecoderResult::Malformed(..)) || read == 0 {
                return Err((5, "Invalid character encoding in VBA input file"));
            }
            if written != 0 {
                text.extend(
                    char::decode_utf16(units[..written].iter().copied())
                        .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER)),
                );
                break;
            }
        }
    }
    Ok(text)
}

impl Run<'_> {
    fn file_number(&mut self, value: Value) -> Result<i16, RuntimeError> {
        let value = self.scalar(value)?;
        match self.coerce(value, &Type::Integer) {
            Ok(Value::Integer(number)) if (1..=511).contains(&number) => Ok(number),
            _ => Err(self.bad_file_number()),
        }
    }

    fn bad_file_number(&self) -> RuntimeError {
        self.fail(52, "Bad file name or number")
    }

    fn input_file(&mut self, number: i16) -> Result<&mut SequentialInput, RuntimeError> {
        if self.sessions[0].output_files.contains_key(&number) {
            return Err(self.fail(54, "File is open for output"));
        }
        let invalid = self.bad_file_number();
        self.sessions[0]
            .input_files
            .get_mut(&number)
            .map(|file| &mut file.input)
            .ok_or(invalid)
    }

    fn file_mode(&self, number: i16) -> Result<OpenFileMode, RuntimeError> {
        self.sessions[0].input_files.get(&number).map(|file| file.mode)
            .or_else(|| self.sessions[0].output_files.get(&number).map(|file| file.mode))
            .ok_or_else(|| self.bad_file_number())
    }

    fn file_position(&mut self, value: Value) -> Result<u32, RuntimeError> {
        let value = self.scalar(value)?;
        match self.coerce(value, &Type::Long)? {
            Value::Long(position) if position > 0 => Ok(position as u32),
            _ => Err(self.fail(5, "The VBA file position must be positive")),
        }
    }

    fn seek_file(&mut self, number: i16, mode: OpenFileMode, position: u32) -> Result<(), RuntimeError> {
        let offset = mode.offset_for(position);
        let io_error = self.fail(57, "Device I/O error");
        if let Some(file) = self.sessions[0].output_files.get_mut(&number) {
            if mode.sequential_output() {
                return Err(self.fail(54, "Seek requires a random-access output file"));
            }
            if offset > u64::from(MAX_FILE_OUTPUT) {
                return Err(self.fail(6, "VBA file offset exceeds the output limit"));
            }
            file.writer.seek(SeekFrom::Start(offset)).map_err(|_| io_error)?;
            file.position = offset as u32;
        } else {
            self.input_file(number)?.reader.seek(SeekFrom::Start(offset)).map_err(|_| io_error)?;
        }
        Ok(())
    }

    fn put_output(
        &mut self, scope: &mut Slots, number: i16, position: Option<u32>, source: &Expression,
    ) -> Result<(), RuntimeError> {
        let mode = self.file_mode(number)?;
        if !matches!(mode, OpenFileMode::Binary | OpenFileMode::Random(_))
            || !self.sessions[0].output_files.contains_key(&number)
        {
            return Err(self.fail(54, "Put requires a writable Binary or Random file"));
        }
        let declared = self.declared_type(scope, source);
        let value = self.evaluate(scope, source)?;
        let mut record = binary_input::encode(&value, declared.as_ref(), matches!(mode, OpenFileMode::Random(_)), self.ansi_encoding()?)
            .map_err(|fault| self.fault(fault))?;
        if let OpenFileMode::Random(length) = mode {
            if record.len() > length as usize {
                return Err(self.fault(binary_input::BAD_RECORD));
            }
            record.resize(length as usize, 0);
        }
        if let Some(position) = position {
            self.seek_file(number, mode, position)?;
        }
        self.write_file_bytes(number, &record)
    }

    fn require_sequential_input(&self, number: i16) -> Result<(), RuntimeError> {
        if !matches!(self.file_mode(number)?, OpenFileMode::Sequential) {
            return Err(self.fail(54, "Bad file mode"));
        }
        Ok(())
    }

    fn get_input(
        &mut self,
        scope: &mut Slots,
        number: i16,
        position: Option<u32>,
        target: &Expression,
    ) -> Result<(), RuntimeError> {
        let mode = self.file_mode(number)?;
        if !matches!(mode, OpenFileMode::Binary | OpenFileMode::Random(_)) {
            return Err(self.fail(54, "Get requires an open Binary or Random file"));
        }

        let mut receivers = Vec::new();
        let argument = self.argument(scope, target)?;
        let argument = self.bind_reference_argument(argument, &mut receivers)?;
        let Argument::Variable(binding) = argument else {
            return Err(self.fail(13, "Get requires a writable variable"));
        };
        if binding.slot.borrow().read_only {
            return Err(self.fail(35, "Assignment to a VBA constant"));
        }
        let kind = binding.slot.borrow().kind.clone();
        let current_length = if kind == Type::String {
            match binding.slot.borrow().read() {
                Value::Text(text) => text.encode_utf16().count(),
                Value::Utf16(units) => units.len(),
                Value::ByteString(bytes) => bytes.len() / 2,
                _ => 0,
            }
        } else {
            0
        };
        let dimensions = match binding.slot.borrow().read() {
            Value::Array(array) if !array.bounds().is_empty() => Some(array.bounds().to_vec()),
            _ => None,
        };
        let encoding = self.ansi_encoding()?;
        let decode = |input: &mut dyn Read, random: bool| {
            match &kind {
                Type::Array(element, declared) if random && declared.is_empty() => {
                    binary_input::read_dynamic_array(input, element, encoding)
                }
                Type::Array(element, _) => {
                    let dimensions = dimensions.as_deref()
                        .ok_or((13, "Get requires a dimensioned array"))?;
                    binary_input::read_array(input, element, dimensions, random, encoding)
                }
                _ => binary_input::read_value(input, &kind, current_length, random, encoding),
            }
        };
        let offset = position.map(|position| mode.offset_for(position));
        let record_length = if let OpenFileMode::Random(length) = mode { Some(length) } else { None };
        let outcome = if let Some(file) = self.sessions[0].output_files.get_mut(&number) {
            if !file.readable {
                return Err(self.fail(54, "File is open for output"));
            }
            let result = binary_input::read_file(&mut file.writer, offset, record_length, decode);
            file.position = file.writer.stream_position().map_err(binary_input::file_error)
                .and_then(|position| u32::try_from(position).map_err(|_| crate::value::OVERFLOW))
                .map_err(|(number, message)| RuntimeError::new(i32::from(number), self.range, message))?;
            result
        } else {
            binary_input::read_file(self.input_file(number)?.reader.as_mut(), offset, record_length, decode)
        };
        let value = outcome.map_err(|error| self.fault(error))?;
        let value = if matches!(kind, Type::Array(..)) { value } else { self.coerce(value, &kind)? };
        let result = binding.slot.borrow_mut().write(value).map_err(|error| self.fault(error));
        drop(receivers);
        result
    }

    fn write_file_fields(
        &mut self,
        scope: &mut Slots,
        number: i16,
        values: &[Expression],
    ) -> Result<(), RuntimeError> {
        if !self.file_mode(number)?.sequential_output() {
            return Err(self.fail(54, "Write # requires a sequential output file"));
        }
        let mut line = String::new();
        for (index, expression) in values.iter().enumerate() {
            let evaluated = self.evaluate(scope, expression)?;
            let value = self.scalar(evaluated)?;
            if index != 0 {
                line.push(',');
            }
            let field = match value {
                Value::Empty => String::new(),
                Value::Null => "#NULL#".into(),
                Value::Boolean(true) => "#TRUE#".into(),
                Value::Boolean(false) => "#FALSE#".into(),
                Value::Error(number) => format!("#ERROR {number}#"),
                Value::Date(serial) => format!("#{}#", crate::date::text(serial)),
                Value::Text(text) => format!("\"{text}\""),
                value if value.is_string() => format!("\"{}\"", value.text()),
                value if value.worksheet_number().is_some() => value.text(),
                _ => return Err(self.fault(crate::value::MISMATCH)),
            };
            if line.len() + field.len() > MAX_TEXT_BYTES {
                return Err(self.fail(14, "VBA sequential output record exceeds its size limit"));
            }
            line.push_str(&field);
        }
        line.push_str("\r\n");
        self.write_file_text(number, line)?;
        self.sessions[0].output_files.get_mut(&number).expect("open output file").column = 0;
        Ok(())
    }

    fn write_file_text(&mut self, number: i16, text: String) -> Result<(), RuntimeError> {
        let encoded = crate::string_conversion::to_ansi(&Value::Text(text), self.ansi_encoding()?)
            .map_err(|fault| self.fault(fault))?;
        self.write_file_bytes(number, &encoded.string_bytes())
    }

    fn print_file(
        &mut self,
        scope: &mut Slots,
        number: i16,
        items: &[PrintItem],
    ) -> Result<(), RuntimeError> {
        use crate::immediate_output::OutputItem;

        if !self.file_mode(number)?.sequential_output() {
            return Err(self.fail(54, "Print # requires a sequential output file"));
        }
        let mut prepared = Vec::with_capacity(items.len());
        let mut size = 0;
        for item in items {
            let item = match item {
                PrintItem::Expression(expression) => {
                    let value = self.evaluate(scope, expression)?;
                    let value = self.scalar(value)?;
                    let text = match value {
                        Value::Null => "Null".into(),
                        Value::Empty => String::new(),
                        Value::Error(number) => format!("Error {number}"),
                        Value::Boolean(_) => value.text(),
                        value if value.is_string() => value.text(),
                        value => {
                            let numeric = !matches!(value, Value::Date(_)) && value.worksheet_number().is_some();
                            let positive = value.worksheet_number().is_some_and(|number| number >= 0.);
                            let value = self.coerce(value, &Type::String)?;
                            let text = value.text();
                            if numeric && positive {
                                format!(" {text} ")
                            } else if numeric {
                                format!("{text} ")
                            } else {
                                text
                            }
                        }
                    };
                    size += text.len();
                    OutputItem::Text(text)
                }
                PrintItem::Comma => OutputItem::Comma,
                PrintItem::Spaces(count) => OutputItem::Spaces(self.print_position(scope, count)?.max(0) as usize),
                PrintItem::Tab(column) => OutputItem::Tab(column.as_ref()
                    .map(|column| self.print_position(scope, column))
                    .transpose()?.map(|column| (column.max(1) - 1) as usize)),
                PrintItem::Semicolon => continue,
            };
            if size > MAX_TEXT_BYTES {
                return Err(self.fail(14, "VBA sequential output record exceeds its size limit"));
            }
            prepared.push(item);
        }
        let file = self.sessions[0].output_files.get(&number).ok_or_else(|| self.bad_file_number())?;
        let mut line = String::new();
        let mut column = file.column;
        let width = file.width;
        for item in prepared {
            const ZONE: usize = 14;
            let spaces = match item {
                OutputItem::Text(text) => {
                    for character in text.chars() {
                        if matches!(character, '\n' | '\r') {
                            column = 0;
                        } else if width != 0 && column >= width {
                            line.push_str("\r\n");
                            column = 1;
                        } else {
                            column += 1;
                        }
                        line.push(character);
                    }
                    0
                }
                OutputItem::Spaces(count) => if width == 0 { count } else { count % width },
                OutputItem::Comma | OutputItem::Tab(None) => {
                    let target = (column / ZONE + 1) * ZONE;
                    if width != 0 && target >= width {
                        column = 0;
                        line.push_str("\r\n");
                        0
                    } else {
                        target - column
                    }
                }
                OutputItem::Tab(Some(target)) => {
                    let target = if width == 0 { target } else { target % width };
                    if target < column {
                        line.push_str("\r\n");
                        column = 0;
                    }
                    target - column
                }
            };
            if line.len() + spaces > MAX_TEXT_BYTES {
                return Err(self.fail(14, "VBA sequential output record exceeds its size limit"));
            }
            for _ in 0..spaces {
                if width != 0 && column >= width {
                    line.push_str("\r\n");
                    column = 0;
                }
                line.push(' ');
                column += 1;
            }
        }
        if !matches!(items.last(), Some(PrintItem::Comma | PrintItem::Semicolon)) {
            line.push_str("\r\n");
            column = 0;
        }
        self.write_file_text(number, line)?;
        self.sessions[0].output_files.get_mut(&number).expect("open output file").column = column;
        Ok(())
    }

    fn write_file_bytes(&mut self, number: i16, bytes: &[u8]) -> Result<(), RuntimeError> {
        let length = u32::try_from(bytes.len()).map_err(|_| self.fault(crate::value::OVERFLOW))?;
        if length > MAX_FILE_OUTPUT - self.file_output_bytes {
            return Err(self.fail(28, "VBA sequential output exceeds its execution limit"));
        }
        let invalid = self.bad_file_number();
        let error = self.fail(61, "Disk full or unable to write VBA output");
        let file = self.sessions[0].output_files.get_mut(&number).ok_or(invalid)?;
        if length > MAX_FILE_OUTPUT - file.position {
            return Err(error);
        }
        let mut remaining = bytes;
        while !remaining.is_empty() {
            match file.writer.write(remaining) {
                Ok(0) => return Err(error),
                Ok(written) => {
                    file.position += written as u32;
                    file.count = file.count.max(file.position);
                    self.file_output_bytes += written as u32;
                    remaining = &remaining[written..];
                }
                Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return Err(error),
            }
        }
        Ok(())
    }

    fn find_file(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [pattern, attributes] = self.bind_intrinsic_arguments(arguments, &["pathname", "attributes"])?;
        if let Some(pattern) = pattern {
            self.sessions[0].directory_search = None;
            let pattern = self.string_argument(pattern)?;
            let attributes = match attributes {
                Some(attributes) => {
                    let Value::Long(attributes) = self.coerce(attributes, &Type::Long)? else { unreachable!() };
                    attributes
                }
                None => 0,
            };
            if !(0..=255).contains(&attributes) {
                return Err(self.fail(5, "Unsupported VBA file attributes"));
            }
            let matches = self.host.matching_files(&pattern, attributes).map_err(|error| self.host_error(error))?;
            self.sessions[0].directory_search = Some(matches.into_iter());
        } else if attributes.is_some() {
            return Err(self.fail(449, "Dir requires PathName when Attributes is supplied"));
        }
        let search = self.sessions[0].directory_search.as_mut()
            .ok_or_else(|| RuntimeError::new(5, self.range, "Dir has no active search"))?;
        if let Some(name) = search.next() {
            Ok(Value::Text(name))
        } else {
            self.sessions[0].directory_search = None;
            Ok(Value::Text(String::new()))
        }
    }

    fn program_settings(&mut self, operation: ProgramSettingOperation, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [app, section, key, parameter] = match operation {
            ProgramSettingOperation::GetAll => {
                let [app, section] = self.bind_intrinsic_arguments(arguments, &["appname", "section"])?;
                [app, section, None, None]
            }
            ProgramSettingOperation::Delete => {
                let [app, section, key] = self.bind_intrinsic_arguments(arguments, &["appname", "section", "key"])?;
                [app, section, key, None]
            }
            ProgramSettingOperation::Save => self.bind_intrinsic_arguments(arguments, &["appname", "section", "key", "setting"] )?,
            ProgramSettingOperation::Get => self.bind_intrinsic_arguments(arguments, &["appname", "section", "key", "default"] )?,
        };
        let mut identifier = |value: Option<Value>| {
            let value = value.ok_or_else(|| self.fail(449, "A program setting name is required"))?;
            let text = self.string_argument(value)?;
            if text.is_empty() || text.contains('\0') || text.encode_utf16().count() > 255 {
                return Err(self.fail(5, "Invalid program setting name"));
            }
            Ok(text)
        };
        let app = identifier(app)?;
        let section = identifier(section)?;
        let key = if matches!(operation, ProgramSettingOperation::Save | ProgramSettingOperation::Get) || key.is_some() {
            Some(identifier(key)?)
        } else {
            None
        };
        match operation {
            ProgramSettingOperation::Save => {
                let parameter = parameter.ok_or_else(|| self.fail(449, "SaveSetting requires a setting value"))?;
                let parameter = self.string_argument(parameter)?;
                self.host.save_program_setting(&app, &section, key.as_deref().expect("required key"), &parameter)
                    .map_err(|error| self.host_error(error))?;
                Ok(Value::Empty)
            }
            ProgramSettingOperation::Delete => {
                self.host.delete_program_settings(&app, &section, key.as_deref())
                    .map_err(|error| self.host_error(error))?;
                Ok(Value::Empty)
            }
            ProgramSettingOperation::Get => {
                let default = parameter.map(|value| self.string_argument(value)).transpose()?.unwrap_or_default();
                let key = key.expect("required key").to_lowercase();
                let values = self.host.program_settings(&app, &section).map_err(|error| self.host_error(error))?;
                Ok(Value::Text(values.into_iter().find(|(name, _)| name.to_lowercase() == key).map_or(default, |(_, value)| value)))
            }
            ProgramSettingOperation::GetAll => {
                let values = self.host.program_settings(&app, &section).map_err(|error| self.host_error(error))?;
                if values.is_empty() { return Ok(Value::Empty); }
                let count = values.len();
                const MAX_PROGRAM_SETTINGS: usize = 100_000;
                if count > MAX_PROGRAM_SETTINGS { return Err(self.fail(7, "Too many program settings")); }
                let (names, values): (Vec<_>, Vec<_>) = values.into_iter().map(|(name, value)| (Value::Text(name), Value::Text(value))).unzip();
                let array = crate::array::VbaArray::from_typed_automation_values(8, vec![(0, count as i32 - 1), (0, 1)], names.into_iter().chain(values).collect())
                    .ok_or_else(|| self.fail(7, "Cannot allocate program settings array"))?;
                Ok(Value::Array(Box::new(array)))
            }
        }
    }

    fn file_copy(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(source), Some(destination)] = self.bind_intrinsic_arguments(arguments, &["source", "destination"])? else {
            return Err(self.fail(449, "FileCopy requires a source and a destination"));
        };
        let source = self.string_argument(source)?;
        let destination = self.string_argument(destination)?;
        fn basename(path: &str) -> Option<&str> {
            std::path::Path::new(path).file_name().and_then(std::ffi::OsStr::to_str)
        }
        let names_match = |first: &str, second: &str| {
            basename(first).zip(basename(second)).is_some_and(|(first, second)| first.eq_ignore_ascii_case(second))
        };
        let project = &self.sessions[0];
        if project.input_files.values().map(|file| file.path.as_str())
            .chain(project.output_files.values().map(|file| file.path.as_str()))
            .any(|path| names_match(path, &source) || names_match(path, &destination))
        {
            return Err(self.fail(55, "File already open"));
        }
        let budget = MAX_FILE_OUTPUT - self.file_output_bytes;
        let count = self.host.copy_file(&source, &destination, budget).map_err(|error| self.host_error(error))?;
        if count > budget {
            return Err(self.fail(28, "VBA file copy exceeds its execution limit"));
        }
        self.file_output_bytes += count;
        Ok(Value::Empty)
    }

    fn free_file(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [range] = self.bind_intrinsic_arguments(arguments, &["rangenumber"])?;
        let available = match range {
            None => 1..=255,
            Some(range) => {
                let range = self.scalar(range)?;
                match self.coerce(range, &Type::Integer)? {
                    Value::Integer(0) => 1..=255,
                    Value::Integer(1) => 256..=511,
                    _ => return Err(self.fail(5, "FreeFile range number must be 0 or 1")),
                }
            }
        };
        let project = &self.sessions[0];
        for number in available {
            if !project.input_files.contains_key(&number)
                && !project.output_files.contains_key(&number)
            {
                return Ok(Value::Integer(number));
            }
        }
        Err(self.fail(67, "Too many files"))
    }

    fn file_attr(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(number), return_type] =
            self.bind_intrinsic_arguments(arguments, &["filenumber", "returntype"])?
        else {
            return Err(self.fail(449, "FileAttr requires FileNumber"));
        };
        let number = self.file_number(number)?;
        let return_type = self.scalar(return_type.unwrap_or(Value::Integer(1)))?;
        if self.coerce(return_type, &Type::Integer)? != Value::Integer(1) {
            return Err(self.fail(5, "FileAttr ReturnType must be 1 on this platform"));
        }
        Ok(Value::Long(self.file_mode(number)?.mode_number()))
    }

    fn read_input_line(&mut self, number: i16) -> Result<String, RuntimeError> {
        let encoding = self.ansi_encoding()?;
        let file = self.input_file(number)?;
        let read = |reader: &mut dyn BufRead| -> std::io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            reader
                .take((MAX_TEXT_BYTES + 2) as u64)
                .read_until(b'\r', &mut bytes)?;
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
                if reader.fill_buf()?.first() == Some(&b'\n') {
                    reader.consume(1);
                }
            } else if bytes.is_empty() {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            Ok(bytes)
        };
        let bytes = read(&mut *file.reader).map_err(|error| self.fault(input_read_error(error)))?;
        if bytes.len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        let (text, _) = encoding.decode_without_bom_handling(&bytes);
        if text.len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(text.into_owned())
    }

    fn input_fields(
        &mut self,
        scope: &mut Slots,
        number: i16,
        targets: &[Expression],
    ) -> Result<(), RuntimeError> {
        self.input_file(number)?;
        let encoding = self.ansi_encoding()?;
        for target in targets {
            if let Expression::Name(name) = target
                && self.variable(scope, name)?.is_none()
                && !self.current_module().explicit
            {
                let (_, suffix) = Type::identifier_suffix(name);
                let kind =
                    suffix.unwrap_or_else(|| self.current_module().default_types.for_name(name));
                scope.insert(
                    name.clone(),
                    new_slot(kind.clone(), Value::default_for(&kind)).into(),
                );
            }
            let argument = self.argument(scope, target)?;
            let mut receivers = Vec::new();
            let Argument::Variable(Binding { slot, .. }) =
                self.bind_reference_argument(argument, &mut receivers)?
            else {
                return Err(self.fail(13, "Input # requires a writable scalar variable"));
            };
            let kind = {
                let variable = slot.borrow();
                if variable.read_only {
                    return Err(self.fail(35, "Assignment to a VBA constant"));
                }
                if matches!(
                    variable.kind,
                    Type::Object | Type::Class(_) | Type::Array(..)
                ) {
                    return Err(self.fail(13, "Input # requires a writable scalar variable"));
                }
                variable.kind.clone()
            };
            let field = read_input_field(&mut *self.input_file(number)?.reader, encoding)
                .map_err(|fault| self.fault(fault))?;
            let value = input_field_value(field, &kind).map_err(|fault| self.fault(fault))?;
            slot.borrow_mut()
                .write(value)
                .map_err(|fault| self.fault(fault))?;
        }
        Ok(())
    }

    fn input_characters(
        &mut self,
        arguments: Vec<Argument>,
        bytes: bool,
    ) -> Result<Value, RuntimeError> {
        let [Some(count), Some(number)] =
            self.bind_intrinsic_arguments(arguments, &["number", "filenumber"])?
        else {
            return Err(self.fail(449, "Input requires Number and FileNumber"));
        };
        let count = self.substring_quantity(count)?;
        if count > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        let number = self.file_number(number)?;
        if bytes {
            let mut data = vec![0; count];
            self.input_file(number)?
                .reader
                .read_exact(&mut data)
                .map_err(|error| self.fault(input_read_error(error)))?;
            return Ok(Value::from_string_bytes(data));
        }
        let encoding = self.ansi_encoding()?;
        let mut decoder = encoding.new_decoder_without_bom_handling();
        let reader = &mut self.input_file(number)?.reader;
        let result = read_ansi_input(&mut **reader, &mut decoder, count)
            .map_err(|fault| self.fault(fault))?;
        if result.len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(Value::Text(result))
    }

    fn print_items(&mut self, scope: &mut Slots, items: &[PrintItem]) -> Result<(), RuntimeError> {
        // limit-ok: item count bounded by parsed VBA Print statement syntax
        use crate::immediate_output::OutputItem;

        // Evaluate the list before writing it so that procedures invoked from
        // expressions can complete their own output before the enclosing list.
        let mut prepared = Vec::with_capacity(items.len());
        let mut bytes = 0;
        for item in items {
            let item = match item {
                PrintItem::Expression(expression) => {
                    let value = self.evaluate(scope, expression)?;
                    let text = self.scalar(value)?.text();
                    bytes += text.len();
                    OutputItem::Text(text)
                }
                PrintItem::Spaces(count) => {
                    let count = self.print_position(scope, count)?.max(0) as usize;
                    bytes += count;
                    OutputItem::Spaces(count)
                }
                PrintItem::Tab(column) => {
                    let column = column
                        .as_ref()
                        .map(|value| self.print_position(scope, value))
                        .transpose()?
                        .map(|column| (column.max(1) - 1) as usize);
                    OutputItem::Tab(column)
                }
                PrintItem::Comma => {
                    bytes += 1;
                    OutputItem::Comma
                }
                PrintItem::Semicolon => continue,
            };
            self.output
                .check_capacity(bytes)
                .map_err(|fault| self.fault(fault))?;
            prepared.push(item);
        }
        let newline = !matches!(items.last(), Some(PrintItem::Comma | PrintItem::Semicolon));
        self.output
            .print(prepared, newline)
            .map_err(|fault| self.fault(fault))
    }

    fn print_position(
        &mut self,
        scope: &mut Slots,
        expression: &Expression,
    ) -> Result<i16, RuntimeError> {
        let value = self.evaluate(scope, expression)?;
        let value = self.scalar(value)?;
        let Value::Integer(position) = self.coerce(value, &Type::Integer)? else {
            unreachable!();
        };
        Ok(position)
    }

    fn module_collator(&self) -> Option<&crate::collation::TextCollator> {
        self.current_module().compare_text.then_some(&self.collator)
    }

    fn fail(&self, number: u16, message: impl Into<String>) -> RuntimeError {
        RuntimeError::new(i32::from(number), self.range, message)
    }

    fn builtin_error_description(&self, number: i32) -> &str {
        self.host
            .builtin_error_description(number)
            .unwrap_or_else(|| default_error_description(number))
    }

    fn fault(&self, (code, message): Fault) -> RuntimeError {
        let localized = self.host.builtin_error_description(i32::from(code));
        self.fail(code, localized.unwrap_or(message))
    }

    fn host_error(&self, error: HostError) -> RuntimeError {
        RuntimeError::new(error.number, self.range, error.message)
    }

    fn scalar(&mut self, mut value: Value) -> Result<Value, RuntimeError> {
        let mut depth = 0;
        while let Value::Instance(instance) = value {
            depth += 1;
            if depth > MAX_CALL_DEPTH {
                return Err(self.fail(28, "VBA default member resolution depth exceeded"));
            }
            if instance.0.collection.is_some() {
                return Err(self.fail(438, "Collection.Item requires an index"));
            }
            value = self.read_class_default(instance, Vec::new())?;
        }
        if value == Value::Nothing {
            return Err(self.fail(91, "Object variable not set"));
        }
        if let Value::Object(object) = value {
            let result = self
                .host
                .member(object, "value", &[])
                .map_err(|error| self.host_error(error))?;
            match result {
                Some(Value::Object(_)) | None => {
                    Err(self.fail(13, "Expected a scalar object value"))
                }
                Some(value) => Ok(value),
            }
        } else {
            Ok(value)
        }
    }

    fn coerce(&self, value: Value, kind: &Type) -> Result<Value, RuntimeError> {
        if let (Value::Object(handle), Type::Class(name)) = (&value, kind)
            && self.host_object_supports_type(*handle, name)
        {
            return Ok(value);
        }
        if let (Value::Instance(instance), Type::Class(name)) = (&value, kind)
            && self.portable_automation_supports_type(instance, name)
        {
            return Ok(value);
        }
        if let (Value::Instance(instance), Type::Class(name)) = (&value, kind)
            && instance.supports_interface(name)
        {
            let mut instance = instance.clone();
            instance.1 = if instance.class_name() == name {
                None
            } else {
                let owner = self.instance_session(&instance)?;
                let contract = self.sessions[owner].classes.get(name)
                    .ok_or_else(|| self.fail(35, format!("VBA interface {name} is unavailable")))?;
                Some(InterfaceView { name: name.clone(), module: Rc::clone(&contract.module.code) })
            };
            return Ok(Value::Instance(instance));
        }
        self.regional_input(value, kind)?
            .convert(kind)
            .map_err(|error| self.fault(error))
    }

    fn host_object_supports_type(&self, object: ObjectHandle, class: &str) -> bool {
        let expected = self.sessions[self.active]
            .automation
            .get(class)
            .map_or(class, |binding| binding.object_type.as_str());
        self.host.object_supports_type(object, expected)
    }

    fn portable_automation_supports_type(&self, instance: &ClassObject, class: &str) -> bool {
        self.sessions[self.active].automation.get(class).is_some_and(|binding| {
            (instance.0.dictionary.is_some() && binding.program_id.eq_ignore_ascii_case("Scripting.Dictionary"))
                || instance.0.regexp.as_ref().is_some_and(|regexp| regexp.supports_type(&binding.object_type))
        })
    }

    fn regional_input(&self, value: Value, kind: &Type) -> Result<Value, RuntimeError> {
        self.regional
            .prepare_conversion_with_date(value, kind, || self.local_date())
            .map_err(|fault| self.fault(fault))
    }

    fn local_date(&self) -> Option<chrono::NaiveDate> {
        crate::date::calendar_day(f64::from(self.host.local_clock().0)).ok()
    }

    fn object(&self, value: Value) -> Result<ObjectHandle, RuntimeError> {
        match value {
            Value::Object(handle) => Ok(handle),
            Value::Nothing => Err(self.fail(91, "Object variable not set")),
            _ => Err(self.fail(424, "Object required")),
        }
    }

    fn evaluated_arguments(
        &mut self,
        scope: &mut Slots,
        expressions: &[Expression],
    ) -> Result<Vec<Value>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| self.evaluate(scope, expression))
            .collect()
    }

    fn plan_host_arguments<'a>(
        &self,
        object: ObjectHandle,
        name: &str,
        expressions: &'a [Expression],
    ) -> Result<HostArguments<'a>, RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA call syntax
        if !expressions
            .iter()
            .any(|expression| matches!(expression, Expression::NamedArgument(..)))
        {
            return Ok(HostArguments {
                count: expressions.len(),
                source: expressions.iter().enumerate().collect(),
            });
        }
        let resolved = self
            .host
            .member_parameter_names(object, name)
            .map_err(|error| self.host_error(error))?;
        let metadata;
        let parameters: &[&str] = if let Some(names) = &resolved {
            metadata = names.iter().map(String::as_str).collect::<Vec<_>>();
            &metadata
        } else {
            self.host.member_parameters(object, name)
        };
        let mut bound = vec![false; parameters.len()];
        let mut source = Vec::with_capacity(expressions.len());
        let mut named = false;
        for (position, expression) in expressions.iter().enumerate() {
            let (index, expression) = match expression {
                Expression::NamedArgument(argument, value) => {
                    named = true;
                    let index = parameters
                        .iter()
                        .position(|parameter| {
                            parameter.eq_ignore_ascii_case(argument)
                                || parameter.to_lowercase() == *argument
                        })
                        .or_else(|| {
                            let alias = self.host.member_parameter_alias(object, name, argument)?;
                            parameters
                                .iter()
                                .position(|parameter| parameter.eq_ignore_ascii_case(alias))
                        })
                        .ok_or_else(|| {
                            self.fail(448, format!("Named argument not found: {argument}"))
                        })?;
                    (index, value.as_ref())
                }
                _ if named => {
                    return Err(self.fail(450, "Positional argument after named argument"));
                }
                expression => (position, expression),
            };
            let slot = bound
                .get_mut(index)
                .ok_or_else(|| self.fail(450, "Wrong number of arguments"))?;
            if *slot {
                return Err(self.fail(
                    450,
                    format!("Argument specified twice: {}", parameters[index]),
                ));
            }
            *slot = true;
            source.push((index, expression));
        }
        Ok(HostArguments {
            count: parameters.len(),
            source,
        })
    }

    fn evaluate_host_arguments(
        &mut self,
        scope: &mut Slots,
        arguments: HostArguments<'_>,
    ) -> Result<Vec<Value>, RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA call syntax
        let mut values = vec![Value::Missing; arguments.count];
        for (index, expression) in arguments.source {
            values[index] = self.evaluate(scope, expression)?;
        }
        Ok(values)
    }

    fn read_host_member(
        &mut self,
        scope: &mut Slots,
        object: ObjectHandle,
        name: &str,
        expressions: &[Expression],
    ) -> Result<Value, RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA call syntax
        let plan = self.plan_host_arguments(object, name, expressions)?;
        let parameters = if plan.count == 0 {
            Vec::new()
        } else {
            self.host
                .writable_parameters(object, name, plan.count)
                .map_err(|error| self.host_error(error))?
        };
        if parameters.is_empty() {
            let arguments = self.evaluate_host_arguments(scope, plan)?;
            return self.call_host_member(object, name, &arguments);
        }

        let mut arguments = vec![Value::Missing; plan.count];
        let mut references = vec![None; plan.count];
        let mut slots: Vec<Option<Rc<RefCell<Variable>>>> = Vec::new();
        let mut inputs = Vec::new();
        let mut kinds = Vec::new();
        let mut outputs_only = Vec::new();
        let mut field_receivers = Vec::new();
        for (index, expression) in plan.source {
            if matches!(expression, Expression::Omitted) {
                continue;
            }
            let Some((_, kind, output_only)) =
                parameters.iter().find(|(position, _, _)| *position == index)
            else {
                arguments[index] = self.evaluate(scope, expression)?;
                continue;
            };
            let argument = self.argument(scope, expression)?;
            let argument = self.bind_reference_argument(argument, &mut field_receivers)?;
            let slot = match &argument {
                Argument::Variable(binding)
                    if !binding.slot.borrow().read_only
                        && binding.slot.borrow().param_entries.is_none() =>
                {
                    Some(Rc::clone(&binding.slot))
                }
                _ => None,
            };
            let value = self.read_argument(argument)?;
            if !automation_reference_matches(&value, *kind, *output_only) {
                return Err(self.fail(13, "ByRef Automation argument type mismatch"));
            }
            let reference = slot.as_ref().and_then(|slot| {
                slots
                    .iter()
                    .position(|entry| entry.as_ref().is_some_and(|entry| {
                        if Rc::ptr_eq(entry, slot) { return true; }
                        match (&entry.borrow().element, &slot.borrow().element) {
                            (Some(left), Some(right)) => Rc::ptr_eq(&left.owner, &right.owner)
                                && left.indexes == right.indexes,
                            _ => false,
                        }
                    }))
            });
            if reference.is_some_and(|n| kinds[n] != *kind) {
                return Err(self.fail(13, "Aliased Automation arguments have different types"));
            }
            if let Some(reference) = reference {
                outputs_only[reference] &= *output_only;
            }
            references[index] = Some(reference.unwrap_or_else(|| {
                let reference = slots.len();
                slots.push(slot);
                inputs.push(value);
                kinds.push(*kind);
                outputs_only.push(*output_only);
                reference
            }));
            arguments[index] = Value::Empty;
        }
        // A later argument may change a live ByRef variable. Read its final
        // value after binding the arguments while the backing array is locked.
        for (((slot, value), &kind), &output_only) in slots.iter().zip(&mut inputs).zip(&kinds).zip(&outputs_only) {
            if let Some(slot) = slot {
                *value = self.read_slot(slot)?;
                if !automation_reference_matches(value, kind, output_only) {
                    return Err(self.fail(13, "ByRef Automation argument type changed"));
                }
            }
        }
        let inputs = inputs.iter().collect::<Vec<_>>();
        let (value, updates) = self
            .host
            .member_with_references(object, name, &arguments, &references, &inputs)
            .map_err(|error| self.host_error(error))?;
        if updates.len() != slots.len() {
            return Err(self.fail(13, "Invalid ByRef Automation updates"));
        }
        // Validate every update before changing any VBA variable.
        let mut changes = Vec::new();
        for (((slot, update), original), kind) in slots.into_iter().zip(updates).zip(inputs).zip(kinds) {
            if !automation_reference_matches(&update, kind, false) {
                return Err(self.fail(13, "ByRef Automation result type mismatch"));
            }
            if let Some(slot) = slot {
                let state = slot.borrow();
                if state.array_locked() || state.element.as_ref().is_some_and(|element| element.owner.borrow().array_iterations != 0) {
                    return Err(self.fault(ARRAY_LOCKED));
                }
                if let (Value::Array(before), Value::Array(after)) = (original, &update)
                    && matches!(&state.kind, Type::Array(_, bounds) if !bounds.is_empty())
                    && before.bounds() != after.bounds()
                {
                    return Err(self.fail(10, "A fixed array cannot be resized"));
                }
                let update = if matches!(state.kind, Type::Variant | Type::Array(_, _)) {
                    update
                } else { self.coerce(update, &state.kind)? };
                changes.push((Rc::clone(&slot), update));
            }
        }
        for (slot, update) in changes {
            slot.borrow_mut()
                .write(update)
                .map_err(|fault| self.fault(fault))?;
        }
        Ok(value)
    }

    fn store(
        &mut self,
        scope: &mut Slots,
        target: &Expression,
        value: Value,
    ) -> Result<(), RuntimeError> {
        let object_receiver_class = match (&value, target) {
            (Value::Object(source), Expression::Member { object, name, .. }) => self
                .host
                .object_setter_receiver_class(name, *source)
                .filter(|class| {
                    self.project_module_index(scope, object, name).is_none()
                        && !matches!(
                            self.declared_type(scope, object),
                            Some(Type::Class(declared)) if !declared.eq_ignore_ascii_case(class)
                        )
                }),
            _ => None,
        };
        let value = if object_receiver_class.is_some() {
            value
        } else {
            self.scalar(value)?
        };
        match target {
            Expression::Name(name)
                if name == "calendar" && self.variable(scope, name)?.is_none() =>
            {
                self.set_calendar(value)
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if name == "calendar"
                && (self.is_vba_library_root(scope, object)?
                    || self.vba_standard_module(scope, object)? == Some(VbaModule::DateTime)) =>
            {
                if !arguments.is_empty() {
                    return Err(self.fail(450, "VBA Calendar does not take arguments"));
                }
                self.set_calendar(value)
            }
            Expression::Name(name) if name == "err" && self.variable(scope, name)?.is_none() => {
                self.set_err_property("number", value)
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if matches!(object.as_ref(), Expression::Name(name) if name == "err")
                && self.variable(scope, "err")?.is_none() =>
            {
                if !arguments.is_empty() {
                    return Err(self.fail(450, format!("Wrong argument count for Err.{name}")));
                }
                self.set_err_property(name, value)
            }
            Expression::Name(name) => {
                let previous = self.variable(scope, name)?.map(|slot| slot.borrow().read());
                if let Some(Value::Instance(instance)) = previous {
                    self.write_class_default(scope, instance, &[], value, PropertyKind::Let)
                } else if let Some(previous) = previous.filter(Value::is_object) {
                    let handle = self.object(previous)?;
                    self.host
                        .set_member(handle, "value", &[], value)
                        .map_err(|error| self.host_error(error))
                } else if self.set_unqualified_property(
                    scope,
                    name,
                    &[],
                    &value,
                    PropertyKind::Let,
                )? {
                    Ok(())
                } else {
                    if self.variable(scope, name)?.is_none()
                        && let Some(identity) = self.current_project_form()
                        && self.assign_designer_member(identity, name, &[], value.clone())?
                    {
                        return Ok(());
                    }
                    self.assign(scope, name, value)
                }
            }
            Expression::Member {
                object,
                name,
                arguments,
            } => {
                if matches!(self.declared_type(scope, object), Some(Type::Record(_))) {
                    return self.set_record_member(scope, object, name, arguments, value, false);
                }
                if let Some(target) = self.project_module_index(scope, object, name) {
                    return self.set_project_member(
                        scope,
                        target,
                        name,
                        arguments,
                        value,
                        PropertyKind::Let,
                    );
                }
                let receiver = self.evaluate(scope, object)?;
                let value = if object_receiver_class.is_some_and(|class| {
                    !matches!(&receiver, Value::Object(handle) if self.host.object_supports_type(*handle, class))
                }) {
                    self.scalar(value)?
                } else {
                    value
                };
                if let Value::Instance(instance) = receiver {
                    return self.set_class_member(
                        scope,
                        instance,
                        name,
                        arguments,
                        value,
                        PropertyKind::Let,
                    );
                }
                let handle = self.object(receiver)?;
                let plan = self.plan_host_arguments(handle, name, arguments)?;
                let arguments = self.evaluate_host_arguments(scope, plan)?;
                let value = self.coerce_host_property_value(handle, name, value)?;
                self.host
                    .set_member(handle, name, &arguments, value)
                    .map_err(|error| self.host_error(error))
            }
            Expression::Call(name, expressions)
                if matches!(name.as_str(), "mid" | "mid$" | "midb" | "midb$")
                    && self.variable(scope, name)?.is_none() =>
            {
                self.replace_mid(scope, expressions, value, name.starts_with("midb"))
            }
            Expression::Call(name, expressions) => {
                if let Some(slot) = self.array_slot(scope, name)? {
                    return self.store_array_element(scope, &slot, expressions, value, false);
                }
                if let Some(receiver) = self.indexed_object_variable(scope, name)? {
                    if let Value::Instance(instance) = receiver {
                        return self.write_class_default(
                            scope,
                            instance,
                            expressions,
                            value,
                            PropertyKind::Let,
                        );
                    }
                    let handle = self.object(receiver)?;
                    let arguments = self.evaluated_arguments(scope, expressions)?;
                    return self
                        .host
                        .set_default_member(handle, &arguments, value)
                        .map_err(|error| self.host_error(error));
                }
                if self.set_unqualified_property(
                    scope,
                    name,
                    expressions,
                    &value,
                    PropertyKind::Let,
                )? {
                    return Ok(());
                }
                let receiver = self.evaluate(scope, target)?;
                let handle = self.object(receiver)?;
                self.host
                    .set_member(handle, "value", &[], value)
                    .map_err(|error| self.host_error(error))
            }
            Expression::Index(object, indexes) => {
                self.store_nested_array_element(scope, object, indexes, value, false)
            }
            _ => Err(self.fail(424, "Invalid VBA assignment target")),
        }
    }

    fn set_unqualified_property(
        &mut self,
        scope: &mut Slots,
        name: &str,
        expressions: &[Expression],
        value: &Value,
        mode: PropertyKind,
    ) -> Result<bool, RuntimeError> {
        if self.variable(scope, name)?.is_some() {
            return Ok(false);
        }
        let (base, suffix) = Type::identifier_suffix(name);
        let current = Rc::clone(self.current_module());
        let (module, instance, target) = if current
            .procedures
            .iter()
            .any(|procedure| procedure.name == base)
        {
            (current, self.current.clone(), self.active)
        } else {
            let mut targets = self.project.values().copied().filter(|&target| {
                (target != self.active || self.current.is_some())
                    && self.sessions[target]
                        .module
                        .code
                        .procedures
                        .iter()
                        .any(|procedure| procedure.name == base && !procedure.private)
            });
            let Some(target) = targets.next() else {
                return Ok(false);
            };
            if targets.next().is_some() {
                return Err(self.fail(35, format!("Ambiguous VBA procedure name: {base}")));
            }
            (Rc::clone(&self.sessions[target].module.code), None, target)
        };
        let local_module = Rc::ptr_eq(&module, self.current_module());
        let setter = module.procedures.iter().find(|procedure| {
            procedure.name == base
                && procedure.property == Some(mode)
                && (!procedure.private || local_module)
        });
        let Some(setter) = setter else {
            // Ordinary procedures and workbook objects retain their existing
            // assignment path, including default-member assignment.
            return Ok(false);
        };
        self.validate_setter_suffix(setter, suffix)?;
        let indexes = self.arguments(scope, expressions)?;
        let arguments = self.bind_setter_arguments(setter, indexes, value.clone())?;
        if let Some(instance) = instance {
            self.call_on_instance(instance, setter, arguments)?;
        } else {
            self.with_project_module(target, setter, arguments)?;
        }
        Ok(true)
    }

    fn set_class_member(
        &mut self,
        scope: &mut Slots,
        instance: ClassObject,
        name: &str,
        expressions: &[Expression],
        value: Value,
        mode: PropertyKind,
    ) -> Result<(), RuntimeError> {
        self.instance_session(&instance)?;
        if instance.0.err_object {
            if !expressions.is_empty() {
                return Err(self.fail(450, format!("Wrong argument count for Err.{name}")));
            }
            if mode != PropertyKind::Let {
                return Err(self.fail(438, "Err properties do not accept object references"));
            }
            return self.set_err_property(name, value);
        }
        if instance.0.form_state.is_some() {
            self.load_user_form(instance.clone())?;
        }
        if let Some(dictionary) = &instance.0.dictionary {
            let arguments = self.arguments(scope, expressions)?;
            return self.set_dictionary_member(dictionary, name, arguments, value);
        }
        if let Some(regexp) = &instance.0.regexp {
            let arguments = self.arguments(scope, expressions)?;
            return self.set_regexp_member(regexp, name, arguments, value);
        }
        let module = Rc::clone(&instance.0.module.code);
        let (base, suffix) = Type::identifier_suffix(name);
        if let Some(interface) = instance.1.clone() {
            let prototype = interface.module.procedures.iter().find(|procedure| {
                procedure.name == base && procedure.property == Some(mode) && !procedure.private
            });
            if prototype.is_some() || interface.exposes_field(base) {
                let implementation = interface.implementation(base);
                if let Some(setter) = module.procedures.iter().find(|procedure| {
                    procedure.name == implementation && procedure.property == Some(mode)
                }) {
                    self.validate_setter_suffix(setter, suffix)?;
                    let mut indexes = self.arguments(scope, expressions)?;
                    if let Some(prototype) = prototype {
                        indexes = self.bind_named(indexes, &prototype.parameters[..prototype.parameters.len() - 1])?;
                    }
                    self.invoke_class_setter(instance, setter, indexes, value)?;
                    return Ok(());
                }
            }
        } else if let Some(setter) = module.procedures.iter().find(|procedure| {
            procedure.name == base
                && procedure.property == Some(mode)
                && (!procedure.private || Rc::ptr_eq(self.current_module(), &module))
        }) {
            self.validate_setter_suffix(setter, suffix)?;
            let indexes = self.arguments(scope, expressions)?;
            self.invoke_class_setter(instance, setter, indexes, value)?;
            return Ok(());
        }
        if let Some(slot) = self.class_field(&instance, name)?
            && (expressions.is_empty()
                || matches!(slot.borrow().value, Value::Array(_))
                || slot.borrow().value.is_object())
        {
            return self.write_member_field(scope, slot, expressions, value, mode);
        }
        if instance.0.form_state.is_some()
            && instance.1.is_none()
            && (mode == PropertyKind::Let || (mode == PropertyKind::Set && name == "picture"))
        {
            let arguments = self.evaluated_arguments(scope, expressions)?;
            if self.assign_designer_member(instance.0.form_load_order.get(), name, &arguments, value)? {
                return Ok(());
            }
        }
        Err(self.fail(
            438,
            format!("Class does not expose a writable property {name}"),
        ))
    }

    fn validate_setter_suffix(
        &self,
        setter: &Procedure,
        suffix: Option<Type>,
    ) -> Result<(), RuntimeError> {
        if let Some(suffix) = suffix
            && setter
                .parameters
                .last()
                .is_some_and(|value| value.declaration.kind != suffix)
        {
            return Err(self.fail(
                13,
                format!("Type-declaration character does not match {}", setter.name),
            ));
        }
        Ok(())
    }

    fn invoke_class_setter(
        &mut self,
        instance: ClassObject,
        setter: &Procedure,
        indexes: Vec<Argument>,
        value: Value,
    ) -> Result<Value, RuntimeError> {
        let arguments = self.bind_setter_arguments(setter, indexes, value)?;
        self.call_on_instance(instance, setter, arguments)
    }

    fn bind_setter_arguments(
        &self,
        setter: &Procedure,
        mut indexes: Vec<Argument>,
        value: Value,
    ) -> Result<Vec<Argument>, RuntimeError> {
        let expected = setter.parameters.len() - 1;
        let variadic =
            self.split_param_array(&mut indexes, expected, setter.param_array.is_some())?;
        indexes = self.bind_named(indexes, &setter.parameters[..expected])?;
        if indexes.len() > expected {
            return Err(self.fail(450, format!("Wrong argument count for {}", setter.name)));
        }
        if indexes.len() < expected {
            indexes.resize_with(expected, || Argument::Unmapped);
        }
        indexes.push(Argument::Value(value));
        indexes.extend(variadic);
        Ok(indexes)
    }

    fn assign_field_slot(
        &self,
        slot: Rc<RefCell<Variable>>,
        value: Value,
        set: bool,
    ) -> Result<(), RuntimeError> {
        let kind = slot.borrow().kind.clone();
        if (set && !matches!(kind, Type::Variant | Type::Object | Type::Class(_)))
            || (!set && matches!(kind, Type::Object | Type::Class(_)))
        {
            return Err(self.fail(13, "Field assignment does not match its declared type"));
        }
        let value = self.coerce(value, &kind)?;
        if slot.borrow().read_only {
            return Err(self.fail(35, "Assignment to a VBA constant"));
        }
        slot.borrow_mut()
            .write(value)
            .map_err(|fault| self.fault(fault))
    }

    fn set_reference(
        &mut self,
        scope: &mut Slots,
        target: &Expression,
        value: Value,
    ) -> Result<(), RuntimeError> {
        if !value.is_object() {
            return Err(self.fail(424, "Object required"));
        }
        if let Value::Instance(instance) = &value {
            self.instance_session(instance)?;
        }
        if let Expression::Member {
            object,
            name,
            arguments,
        } = target
        {
            if matches!(self.declared_type(scope, object), Some(Type::Record(_))) {
                return self.set_record_member(scope, object, name, arguments, value, true);
            }
            if let Some(target) = self.project_module_index(scope, object, name) {
                return self.set_project_member(
                    scope,
                    target,
                    name,
                    arguments,
                    value,
                    PropertyKind::Set,
                );
            }
            match self.evaluate(scope, object)? {
                Value::Instance(instance) => {
                    return self.set_class_member(
                        scope,
                        instance,
                        name,
                        arguments,
                        value,
                        PropertyKind::Set,
                    );
                }
                Value::Object(handle)
                    if self.host.handles_reference_member_assignment(handle, name) =>
                {
                    let plan = self.plan_host_arguments(handle, name, arguments)?;
                    let arguments = self.evaluate_host_arguments(scope, plan)?;
                    return self
                        .host
                        .set_member(handle, name, &arguments, value)
                        .map_err(|error| self.host_error(error));
                }
                _ => {}
            }
        }
        if let Expression::Call(name, indexes) = target {
            if let Some(slot) = self.array_slot(scope, name)? {
                return self.store_array_element(scope, &slot, indexes, value, true);
            }
            match self.indexed_object_variable(scope, name)? {
                Some(Value::Instance(instance)) => {
                    return self.write_class_default(scope, instance, indexes, value, PropertyKind::Set);
                }
                Some(Value::Object(handle)) => {
                    let arguments = self.evaluated_arguments(scope, indexes)?;
                    return self.host.set_default_member(handle, &arguments, value)
                        .map_err(|error| self.host_error(error));
                }
                Some(Value::Nothing) => return Err(self.fail(91, "Object variable not set")),
                _ => {}
            }
        }
        let binding = match target {
            Expression::Name(name) => Some((name, &[][..])),
            Expression::Call(name, arguments) => Some((name, arguments.as_slice())),
            _ => None,
        };
        if let Some((name, arguments)) = binding
            && self.set_unqualified_property(scope, name, arguments, &value, PropertyKind::Set)?
        {
            return Ok(());
        }
        if let Expression::Index(object, indexes) = target {
            return self.store_nested_array_element(scope, object, indexes, value, true);
        }
        let Expression::Name(name) = target else {
            return Err(self.fail(438, "Object property assignment is unavailable"));
        };
        if let Some(slot) = self.variable(scope, name)?
            && !matches!(
                slot.borrow().kind,
                Type::Variant | Type::Object | Type::Class(_)
            )
        {
            return Err(self.fail(13, "The variable cannot hold an object reference"));
        }
        self.assign(scope, name, value)
    }

    fn array_slot(
        &self,
        scope: &Slots,
        name: &str,
    ) -> Result<Option<Rc<RefCell<Variable>>>, RuntimeError> {
        if self
            .current_module()
            .procedures
            .iter()
            .any(|proc| proc.matches_name(name) && readable_procedure(proc))
        {
            return Ok(None);
        }
        Ok(self
            .variable(scope, name)?
            .filter(|slot| slot.borrow().array_contents().is_some()))
    }

    fn iteration_owner(
        &self,
        scope: &Slots,
        collection: &Expression,
    ) -> Result<Option<Rc<RefCell<Variable>>>, RuntimeError> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        let slot = match collection {
            Expression::Name(name) => self.variable(scope, name)?,
            Expression::Call(name, indexes) if indexes.is_empty() => {
                self.array_slot(scope, name)?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if arguments.is_empty() => self
                .project_module_index(scope, object, name)
                .and_then(|module| self.project_field(module, name)),
            Expression::Group(inner) => return self.iteration_owner(scope, inner),
            _ => None,
        };
        Ok(slot.filter(|slot| slot.borrow().array_contents().is_some()))
    }

    fn array_index(&mut self, value: Value) -> Result<i32, RuntimeError> {
        let Value::Long(index) = self
            .scalar(value)?
            .convert(&Type::Long)
            .map_err(|f| self.fault(f))?
        else {
            unreachable!()
        };
        Ok(index)
    }

    fn array_indexes(
        &mut self,
        scope: &mut Slots,
        expressions: &[Expression],
    ) -> Result<Vec<i32>, RuntimeError> {
        expressions
            .iter()
            .map(|expression| {
                let value = self.evaluate(scope, expression)?;
                self.array_index(value)
            })
            .collect()
    }

    fn param_entry(
        &self,
        slot: &Variable,
        indexes: &[i32],
    ) -> Result<Option<Rc<RefCell<Variable>>>, RuntimeError> {
        let Some(entries) = &slot.param_entries else {
            return Ok(None);
        };
        let entry = match indexes {
            [index] => usize::try_from(*index)
                .ok()
                .and_then(|index| entries.get(index)),
            _ => None,
        };
        entry
            .cloned()
            .map(Some)
            .ok_or_else(|| self.fault(crate::array::SUBSCRIPT))
    }

    fn store_array_element(
        &mut self,
        scope: &mut Slots,
        slot: &RefCell<Variable>,
        expressions: &[Expression],
        value: Value,
        set: bool,
    ) -> Result<(), RuntimeError> {
        let indexes = self.array_indexes(scope, expressions)?;
        if let Some(entry) = self.param_entry(&slot.borrow(), &indexes)? {
            let mut entry = entry.borrow_mut();
            let value = self.coerce(value, &entry.kind)?;
            return entry.write(value).map_err(|fault| self.fault(fault));
        }
        let element = slot.borrow().array_contents().map(|array| array.element.clone())
            .ok_or_else(|| self.fail(13, "Expected an array"))?;
        if (set && !matches!(element, Type::Variant | Type::Object | Type::Class(_)))
            || (!set && matches!(element, Type::Object | Type::Class(_)))
        {
            return Err(self.fail(
                13,
                "Array element assignment does not match the declared type",
            ));
        }
        let value = self.coerce(value, &element)?;
        slot.borrow_mut().put_array_element(indexes, value).map_err(|fault| self.fault(fault))
    }

    fn store_nested_array_element(
        &mut self,
        scope: &mut Slots,
        mut base: &Expression,
        indexes: &[Expression],
        value: Value,
        set: bool,
    ) -> Result<(), RuntimeError> {
        let mut components = vec![indexes];
        while let Expression::Index(object, indexes) = base {
            components.push(indexes);
            base = object;
        }
        let argument = self.argument(scope, base)?;
        let receiver = match &argument {
            Argument::Value(value) | Argument::Element { value, .. } if value.is_object() => {
                Some(value.clone())
            }
            Argument::Variable(Binding { slot, .. }) | Argument::Field(slot, _) => {
                let may_hold_object = {
                    let variable = slot.borrow();
                    variable.value.is_object() || variable.element.is_some()
                };
                if may_hold_object {
                    Some(self.read_slot(slot)?).filter(Value::is_object)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(mut receiver) = receiver {
            for intermediate in components.iter().skip(1).rev() {
                receiver = self.read_indexed_value(scope, receiver, intermediate)?;
            }
            if let Value::Instance(instance) = receiver {
                let mode = if set { PropertyKind::Set } else { PropertyKind::Let };
                return self.write_class_default(scope, instance, indexes, value, mode);
            }
            let handle = self.object(receiver)?;
            let plan = self.plan_host_arguments(handle, "item", indexes)?;
            let arguments = self.evaluate_host_arguments(scope, plan)?;
            return self
                .host
                .set_default_member(handle, &arguments, value)
                .map_err(|error| self.host_error(error));
        }
        let mut field_receivers = Vec::new();
        let Argument::Variable(Binding { slot, .. }) =
            self.bind_reference_argument(argument, &mut field_receivers)?
        else {
            return Err(self.fail(424, "Nested assignment requires a writable array"));
        };
        let path = components
            .into_iter()
            .rev()
            .map(|expressions| self.array_indexes(scope, expressions))
            .collect::<Result<Vec<_>, _>>()?;
        let mut slot = slot.borrow_mut();
        if slot.read_only {
            return Err(self.fail(35, "Assignment to a VBA constant"));
        }
        let mut snapshot = slot.read();
        self.replace_nested_array_value(&mut snapshot, &path, value, set)?;
        slot.write(snapshot).map_err(|fault| self.fault(fault))
    }

    fn replace_nested_array_value(
        &self,
        current: &mut Value,
        path: &[Vec<i32>],
        value: Value,
        set: bool,
    ) -> Result<(), RuntimeError> {
        // limit-ok: remaining index chain length bounded by expression depth < 64
        let Value::Array(array) = current else {
            return Err(self.fail(13, "Expected a nested array"));
        };
        let (indexes, remaining) = path
            .split_first()
            .expect("nested assignment has subscripts");
        let replacement = if remaining.is_empty() {
            let object = matches!(array.element, Type::Object | Type::Class(_));
            if (set && !object && array.element != Type::Variant) || (!set && object) {
                return Err(self.fail(
                    13,
                    "Array element assignment does not match the declared type",
                ));
            }
            self.coerce(value, &array.element)?
        } else {
            let mut child = array.get(indexes).map_err(|fault| self.fault(fault))?;
            self.replace_nested_array_value(&mut child, remaining, value, set)?;
            child
        };
        array
            .insert(indexes.clone(), replacement)
            .map_err(|fault| self.fault(fault))
    }

    fn align_string(
        &mut self,
        scope: &mut Slots,
        target: &Expression,
        value: Value,
        right: bool,
    ) -> Result<(), RuntimeError> {
        // limit-ok: fixed-length VBA string width bounded by MAX_TEXT_BYTES
        let argument = self.argument(scope, target)?;
        let mut receivers = Vec::new();
        let Argument::Variable(Binding { slot, .. }) =
            self.bind_reference_argument(argument, &mut receivers)?
        else {
            return Err(self.fail(13, "LSet and RSet require a writable String variable"));
        };
        let kind = slot.borrow().kind.clone();
        if matches!(kind, Type::Record(_)) {
            if right {
                return Err(self.fail(13, "RSet requires a String variable"));
            }
            let value = self.copy_record_layout(value, &kind)?;
            return slot.borrow_mut().write(value).map_err(|fault| self.fault(fault));
        }
        let width = {
            let variable = slot.borrow();
            let current = variable.read();
            match variable.kind {
                Type::FixedString(width) => width,
                Type::String | Type::Variant if current.is_string() => current.utf16().len(),
                Type::Variant if current == Value::Empty => 0,
                _ => return Err(self.fail(13, "LSet and RSet require a String variable")),
            }
        };
        let value = self.scalar(value)?;
        let value = self.coerce(value, &Type::String)?;
        let units = value.utf16();
        let copied = width.min(units.len());
        let offset = if right { width - copied } else { 0 };
        let mut aligned = vec![u16::from(b' '); width];
        aligned[offset..offset + copied].copy_from_slice(&units[..copied]);
        slot.borrow_mut()
            .write(Value::from_utf16(aligned))
            .map_err(|fault| self.fault(fault))
    }

    fn replace_mid(
        &mut self,
        scope: &mut Slots,
        arguments: &[Expression],
        replacement: Value,
        byte_offsets: bool,
    ) -> Result<(), RuntimeError> {
        let [target, start, optional @ ..] = arguments else {
            return Err(self.fail(450, "Mid assignment requires a target and start position"));
        };
        let (slot, index_expressions) = match target {
            Expression::Name(name) => (self.variable(scope, name)?, None),
            Expression::Call(name, expressions) => (self.variable(scope, name)?, Some(expressions)),
            Expression::Member {
                object,
                name,
                arguments,
            } if matches!(self.declared_type(scope, object), Some(Type::Record(_))) => {
                let field = self.record_member(scope, object, name, arguments)?;
                let mut receivers = Vec::new();
                let Argument::Variable(binding) = self.bind_reference_argument(field, &mut receivers)? else {
                    return Err(self.fail(13, "Mid assignment requires a writable record field"));
                };
                (Some(binding.slot), None)
            }
            Expression::Member {
                object,
                name,
                arguments,
            } => {
                let receiver = self.evaluate(scope, object)?;
                let Value::Instance(instance) = receiver else {
                    return Err(self.fail(13, "Mid assignment requires a bound VBA field"));
                };
                (
                    self.class_field(&instance, name)?,
                    (!arguments.is_empty()).then_some(arguments),
                )
            }
            _ => return Err(self.fail(13, "Mid assignment requires a String or Variant variable")),
        };
        let mut slot =
            slot.ok_or_else(|| self.fail(5, "Mid assignment start is outside the string"))?;
        let mut indexes = index_expressions
            .map(|expressions| self.array_indexes(scope, expressions))
            .transpose()?;
        if let Some(subscripts) = &indexes {
            let entry = self.param_entry(&slot.borrow(), subscripts)?;
            if let Some(entry) = entry {
                slot = entry;
                indexes = None;
            }
        }
        let start = self.evaluate(scope, start)?;
        let start = self
            .substring_quantity(start)?
            .checked_sub(1)
            .ok_or_else(|| self.fail(5, "Mid assignment start is outside the string"))?;
        let length = match optional {
            [] | [Expression::Omitted] => usize::MAX,
            [expression] => {
                let value = self.evaluate(scope, expression)?;
                self.substring_quantity(value)?
            }
            _ => return Err(self.fail(450, "Wrong argument count for Mid assignment")),
        };
        let replacement = self.coerce(replacement, &Type::String)?;
        let mut slot = slot.borrow_mut();
        if slot.read_only {
            return Err(self.fail(35, "Assignment to a VBA constant"));
        }
        if let Some(indexes) = indexes {
            if slot.array_iterations != 0 {
                return Err(self.fault(ARRAY_LOCKED));
            }
            let Value::Array(array) = &mut slot.value else {
                return Err(self.fail(13, "Expected an array"));
            };
            let old = array.get(&indexes).map_err(|fault| self.fault(fault))?;
            let new = self.mid_replacement(
                &array.element,
                old,
                &replacement,
                start,
                length,
                byte_offsets,
            )?;
            array
                .insert(indexes, new)
                .map_err(|fault| self.fault(fault))?;
        } else {
            let value = self.mid_replacement(
                &slot.kind,
                slot.read(),
                &replacement,
                start,
                length,
                byte_offsets,
            )?;
            slot.write(value).map_err(|fault| self.fault(fault))?;
        }
        Ok(())
    }

    fn mid_replacement(
        &self,
        kind: &Type,
        old: Value,
        replacement: &Value,
        start: usize,
        length: usize,
        byte_offsets: bool,
    ) -> Result<Value, RuntimeError> {
        if !matches!(kind, Type::FixedString(_) | Type::String | Type::Variant) {
            return Err(self.fail(13, "Mid assignment requires a String or Variant variable"));
        }
        let old = self.coerce(old, &Type::String)?;
        let result = if byte_offsets {
            let mut bytes = old.string_bytes().into_owned();
            let tail = bytes
                .get_mut(start..)
                .filter(|tail| !tail.is_empty())
                .ok_or_else(|| self.fail(5, "Mid assignment start is outside the string"))?;
            let source = replacement.string_bytes();
            let count = tail.len().min(length).min(source.len());
            tail[..count].copy_from_slice(&source[..count]);
            Value::from_string_bytes(bytes)
        } else {
            let mut units = old.utf16().into_owned();
            let tail = units
                .get_mut(start..)
                .filter(|tail| !tail.is_empty())
                .ok_or_else(|| self.fail(5, "Mid assignment start is outside the string"))?;
            let source = replacement.utf16();
            let count = tail.len().min(length).min(source.len());
            tail[..count].copy_from_slice(&source[..count]);
            if matches!(old, Value::ByteString(_)) {
                let mut bytes: Vec<_> = units.into_iter().flat_map(u16::to_le_bytes).collect();
                bytes.extend_from_slice(old.string_bytes().as_chunks::<2>().1);
                Value::from_string_bytes(bytes)
            } else {
                Value::from_utf16(units)
            }
        };
        if result.text().len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(result)
    }

    fn resolve_array_target(
        &mut self,
        scope: &mut Slots,
        target: &Expression,
    ) -> Result<Option<Argument>, RuntimeError> {
        match target {
            Expression::Name(name) => {
                Ok(self.variable_binding(scope, name)?.map(Argument::Variable))
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if arguments.is_empty() => {
                if matches!(self.declared_type(scope, object), Some(Type::Record(_))) {
                    return self.record_member(scope, object, name, arguments).map(Some);
                }
                if let Some(module) = self.project_module_index(scope, object, name) {
                    return self
                        .project_field(module, name)
                        .map(Binding::from)
                        .map(Argument::Variable)
                        .map(Some)
                        .ok_or_else(|| {
                            self.fail(35, format!("Public VBA field not found: {name}"))
                        });
                }
                let receiver = self.evaluate(scope, object)?;
                match receiver {
                    Value::Instance(instance) => self
                        .class_field(&instance, name)?
                        .map(|slot| Argument::Field(slot, instance))
                        .map(Some)
                        .ok_or_else(|| {
                            self.fail(438, format!("Class does not expose field {name}"))
                        }),
                    Value::Nothing => Err(self.fail(91, "Object variable not set")),
                    _ => Err(self.fail(438, "Array operation requires a VBA field")),
                }
            }
            _ => Err(self.fail(13, "Array operation requires a VBA variable")),
        }
    }

    fn declare_redim_locals(
        &self,
        scope: &mut Slots,
        statements: &[Statement],
    ) -> Result<(), RuntimeError> {
        visit_statements(statements, &mut |statement| {
            let Instruction::ReDim { arrays, .. } = &statement.kind else {
                return Ok(());
            };
            for array in arrays {
                let Expression::Name(identifier) = &array.target else {
                    continue;
                };
                let (name, suffix) = Type::identifier_suffix(identifier);
                if self.variable_by_name(scope, name)?.is_none() {
                    let element = array
                        .element
                        .clone()
                        .or(suffix)
                        .unwrap_or_else(|| self.current_module().default_types.for_name(name));
                    let kind = Type::Array(Box::new(element), Vec::new());
                    scope.insert(
                        name.to_owned(),
                        new_slot(kind.clone(), Value::default_for(&kind)).into(),
                    );
                }
            }
            Ok(())
        })
    }

    fn resize_array(
        &mut self,
        scope: &mut Slots,
        spec: &crate::syntax::ResizeArray,
        preserve: bool,
    ) -> Result<(), RuntimeError> {
        use crate::{VbaArray, array::SUBSCRIPT};
        let base = self.current_module().array_base;
        let bounds = spec
            .bounds
            .iter()
            .map(|(lower, upper)| {
                let lower = match lower {
                    Some(lower) => {
                        let value = self.evaluate(scope, lower)?;
                        self.array_index(value)?
                    }
                    None => base,
                };
                let value = self.evaluate(scope, upper)?;
                let upper = self.array_index(value)?;
                if lower > upper {
                    return Err(self.fault(SUBSCRIPT));
                }
                Ok((lower, upper))
            })
            .collect::<Result<Vec<_>, RuntimeError>>()?;

        let (slot, _receiver) = match self.resolve_array_target(scope, &spec.target)? {
            Some(Argument::Variable(Binding { slot, .. })) => (slot, None),
            Some(Argument::Field(slot, receiver)) => (slot, Some(receiver)),
            None if let Expression::Name(name) = &spec.target => {
                return Err(self.fail(35, format!("Variable not defined: {name}")));
            }
            _ => unreachable!("array target resolves to a variable or field"),
        };
        let mut slot = slot.borrow_mut();
        if slot.param_entries.is_some() {
            return Err(self.fail(13, "ReDim cannot resize ParamArray"));
        }
        if slot.array_locked() || matches!(&slot.kind, Type::Array(_, bounds) if !bounds.is_empty())
        {
            return Err(self.fault(ARRAY_LOCKED));
        }
        let alias_value = (slot.element.is_some() || slot.record_field.is_some()).then(|| slot.read());
        let current = alias_value.as_ref().unwrap_or(&slot.value);
        let (element, typed) = match (&slot.kind, current) {
            (Type::Array(element, fixed), _) if fixed.is_empty() => {
                (element.as_ref().clone(), true)
            }
            (Type::Variant, Value::Array(array)) => (array.element.clone(), false),
            (Type::Variant, _) => (Type::Variant, false),
            _ => return Err(self.fail(13, "ReDim requires a dynamic array or Variant")),
        };
        let requested = spec.element.as_ref().unwrap_or(&element);
        if (typed || preserve && matches!(current, Value::Array(_))) && *requested != element {
            return Err(self.fail(13, "ReDim cannot change the array element type"));
        }
        if preserve {
            if let Some(Value::Array(mut array)) = alias_value {
                array
                    .resize(bounds, true)
                    .map_err(|fault| self.fault(fault))?;
                return slot
                    .write(Value::Array(array))
                    .map_err(|fault| self.fault(fault));
            }
            if let Value::Array(array) = &mut slot.value {
                return array
                    .resize(bounds, true)
                    .map_err(|fault| self.fault(fault));
            }
        }
        slot.write(Value::Array(Box::new(VbaArray::new(
            requested.clone(),
            bounds,
        ))))
        .map_err(|fault| self.fault(fault))
    }

    fn indexed_object_variable(
        &mut self,
        scope: &Slots,
        name: &str,
    ) -> Result<Option<Value>, RuntimeError> {
        // An object-valued Function return slot must not intercept recursive calls.
        if self
            .current_module()
            .procedures
            .iter()
            .any(|procedure| procedure.matches_name(name) && readable_procedure(procedure))
        {
            return Ok(None);
        }
        self.variable(scope, name)?
            .map(|slot| self.read_slot(&slot))
            .transpose()
            .map(|value| value.filter(Value::is_object))
    }

    fn tick(&mut self) -> Result<(), RuntimeError> {
        if self.debugging
            && self
                .host
                .debugger()
                .is_some_and(|debugger| debugger.stop_requested())
        {
            return Err(self.abort_debugger());
        }
        self.remaining = self
            .remaining
            .checked_sub(1)
            .ok_or_else(|| self.fail(28, "Execution limit exceeded"))?;
        Ok(())
    }

    fn local_variable(&self, scope: &Slots, name: &str) -> Option<Binding> {
        scope.get(name).cloned().or_else(|| match &self.current {
            Some(instance) => instance.0.fields.borrow().get(name).cloned(),
            None => self.sessions[self.active].globals.get(name).cloned(),
        })
    }

    fn variable(
        &self,
        scope: &Slots,
        name: &str,
    ) -> Result<Option<Rc<RefCell<Variable>>>, RuntimeError> {
        Ok(self
            .variable_binding(scope, name)?
            .map(|binding| binding.slot))
    }

    fn variable_binding(&self, scope: &Slots, name: &str) -> Result<Option<Binding>, RuntimeError> {
        let (base, kind) = Type::identifier_suffix(name);
        let base_slot = self.variable_by_name(scope, base)?;
        if let Some(kind) = kind {
            if let Some(slot) = base_slot {
                if !slot.declared_kind().matches_identifier_suffix(&kind) {
                    return Err(self.fail(
                        13,
                        format!("Type-declaration character does not match {base}"),
                    ));
                }
                return Ok(Some(slot));
            }
            return self.variable_by_name(scope, name);
        }
        Ok(base_slot)
    }

    fn variable_by_name(&self, scope: &Slots, name: &str) -> Result<Option<Binding>, RuntimeError> {
        let local = self.local_variable(scope, name);
        if local.is_some() {
            return Ok(local);
        }
        let module = self.current_module();
        if self.project.contains_key(name)
            || module
                .procedures
                .iter()
                .any(|procedure| procedure.matches_name(name) && readable_procedure(procedure))
            || crate::syntax::enum_member(&module.enums, name).is_some()
        {
            return Ok(None);
        }
        let mut matches = self
            .project
            .values()
            .copied()
            .filter(|&index| index != self.active || self.current.is_some())
            .filter_map(|index| self.project_field(index, name));
        let first = matches.next();
        if matches.next().is_some()
            || first.is_some()
                && (self.project_procedure(name, false)?.is_some()
                    || self.project_enum_member(name)?.is_some())
        {
            return Err(self.fail(35, format!("Ambiguous VBA name: {name}")));
        }
        if let Some(first) = first {
            return Ok(Some(first.into()));
        }
        if let Some(instance) = self.sessions[0].default_instances.get(name)
            && self.project_procedure(name, false)?.is_none()
            && self.project_enum_member(name)?.is_none()
        {
            return Ok(Some(instance.clone()));
        }
        Ok(None)
    }

    fn assign(&self, scope: &mut Slots, name: &str, value: Value) -> Result<(), RuntimeError> {
        if let Some(slot) = self.variable(scope, name)? {
            let mut slot = slot.borrow_mut();
            if slot.read_only {
                return Err(self.fail(35, "Assignment to a VBA constant"));
            }
            let value = self.coerce(value, &slot.kind)?;
            slot.write(value).map_err(|fault| self.fault(fault))?;
        } else if crate::syntax::enum_member(&self.current_module().enums, name).is_some()
            || self.project_enum_member(name)?.is_some()
        {
            return Err(self.fail(35, "Assignment to a VBA enum member"));
        } else if self.current_module().explicit {
            return Err(self.fail(35, format!("Variable not defined: {name}")));
        } else {
            let (_, suffix) = Type::identifier_suffix(name);
            let kind = suffix.unwrap_or_else(|| self.current_module().default_types.for_name(name));
            let value = self.coerce(value, &kind)?;
            scope.insert(name.into(), new_slot(kind, value).into());
        }
        Ok(())
    }

    fn project_public_enums(&self) -> impl Iterator<Item = (&str, &BTreeMap<String, Value>)> {
        let modules = self
            .project
            .values()
            .copied()
            .filter(|&index| index != self.active || self.current.is_some())
            .map(|index| &self.sessions[index].module)
            .chain(
                self.sessions[self.active]
                    .classes
                    .values()
                    .map(|class| &class.module),
            );
        modules.flat_map(|module| {
            module
                .code
                .public_enums
                .iter()
                .map(|name| (name.as_str(), &module.code.enums[name]))
        })
    }

    fn project_enum(&self, name: &str) -> Result<Option<&BTreeMap<String, Value>>, RuntimeError> {
        let mut matches = self
            .project_public_enums()
            .filter_map(|(candidate, members)| (name == candidate).then_some(members));
        let result = matches.next();
        if matches.next().is_some() {
            return Err(self.fail(35, format!("Ambiguous VBA enumeration: {name}")));
        }
        Ok(result)
    }

    fn project_enum_member(&self, name: &str) -> Result<Option<&Value>, RuntimeError> {
        let mut matches = self
            .project_public_enums()
            .filter_map(|(_, members)| members.get(name));
        let result = matches.next();
        if matches.next().is_some() {
            return Err(self.fail(35, format!("Ambiguous VBA enum member: {name}")));
        }
        Ok(result)
    }

    fn call(
        &mut self,
        name: &str,
        arguments: Vec<Argument>,
        two_index_arguments: bool,
    ) -> Result<Value, RuntimeError> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(self.fail(28, "VBA procedure call depth exceeded"));
        }
        self.tick()?;
        let module = Rc::clone(self.current_module());
        if let Some(procedure) = module
            .procedures
            .iter()
            .find(|procedure| simple_procedure_matches(procedure, name, two_index_arguments))
        {
            self.validate_procedure_result_suffix(procedure, name)?;
            self.enter_procedure(procedure, arguments)
        } else if let Some(target) = self.project_procedure(name, two_index_arguments)? {
            self.call_project_module(target, name, arguments)
        } else if let Some(intrinsic) = Intrinsic::resolve(name) {
            self.intrinsic(name, intrinsic, arguments)
        } else if name == "userforms" {
            if arguments.is_empty() {
                self.user_forms_object()
            } else {
                self.invoke_user_forms_member("item", arguments)
            }
        } else {
            self.call_host_global(name, arguments)
        }
    }

    fn call_host_global(&mut self, name: &str, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA call syntax
        if matches!(name, "show" | "hide" | "scroll")
            && let Some(form) = self.current.clone().filter(|form| form.0.form_state.is_some())
        {
            return self.invoke_designer_member(form, name, arguments)?
                .ok_or_else(|| self.fail(438, format!("The UserForm does not expose {name}")));
        }
        let values = if arguments
            .iter()
            .any(|arg| matches!(arg, Argument::Named(..)))
        {
            let parameters = self.host.global_parameters(name);
            let mut slots = vec![None; parameters.len()];
            self.bind_argument_values(arguments, parameters, &mut slots)?;
            slots
                .into_iter()
                .map(|value| value.unwrap_or(Value::Missing))
                .collect()
        } else {
            arguments
                .into_iter()
                .map(|argument| self.read_argument(argument))
                .collect::<Result<Vec<_>, _>>()?
        };
        if name == "evaluate"
            && let Some(result) = self.evaluate_project_function(None, &values)?
        {
            return Ok(result);
        }
        if (name == "run" || (values.is_empty() && matches!(name, "calculate" | "calculatefull" | "calculatefullrebuild")))
            && let Some(application) = self.host.application_run_receiver()
        {
            return self.call_host_member(application, name, &values);
        }
        if matches!(name, "load" | "unload")
            && let [Value::Instance(instance)] = values.as_slice()
            && instance.0.form_state.is_some()
        {
            if name == "load" {
                self.load_user_form(instance.clone())?;
            } else {
                self.unload_user_form(instance.clone(), 1)?;
            }
            return Ok(Value::Empty);
        }
        if let Some(identity) = self.current_project_form()
            && let Some(value) = self.host.project_form_member(identity, name, &values)
                .map_err(|error| self.host_error(error))?
        {
            return Ok(value);
        }
        self.host
            .global(name, &values)
            .map_err(|error| self.host_error(error))?
            .ok_or_else(|| self.fail(35, format!("Sub or Function not defined: {name}")))
    }

    fn project_procedure(
        &self,
        name: &str,
        two_index_arguments: bool,
    ) -> Result<Option<usize>, RuntimeError> {
        // A same-named module takes precedence over public procedures elsewhere.
        if self.project.contains_key(Type::identifier_suffix(name).0) {
            return Ok(None);
        }
        let mut matches = self.project.values().copied().filter(|&index| {
            (index != self.active || self.current.is_some())
                && self.sessions[index]
                    .module
                    .code
                    .procedures
                    .iter()
                    .any(|procedure| {
                        !procedure.private
                            && simple_procedure_matches(procedure, name, two_index_arguments)
                    })
        });
        let target = matches.next();
        if matches.next().is_some() {
            return Err(self.fail(35, format!("Ambiguous VBA procedure name: {name}")));
        }
        Ok(target)
    }

    fn call_project_module(
        &mut self,
        target: usize,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let module = Rc::clone(&self.sessions[target].module.code);
        let procedure = module
            .procedures
            .iter()
            .find(|procedure| {
                simple_procedure_matches(procedure, name, false)
                    && (!procedure.private || self.current.is_none() && target == self.active)
            })
            .ok_or_else(|| self.fail(35, format!("Public VBA procedure not found: {name}")))?;
        self.validate_procedure_result_suffix(procedure, name)?;
        self.with_project_module(target, procedure, arguments)
    }

    fn coerce_host_property_value(&self, receiver: ObjectHandle, name: &str, value: Value) -> Result<Value, RuntimeError> {
        if self.host.coerce_member_to_string(receiver, name, &value) {
            self.coerce(value, &Type::String)
        } else {
            Ok(value)
        }
    }

    fn evaluate_project_function(
        &mut self,
        receiver: Option<ObjectHandle>,
        arguments: &[Value],
    ) -> Result<Option<Value>, RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA call syntax
        let mut targets = Vec::new();
        let sessions = &self.sessions;
        let mut resolve = |name: &str| {
            let key = name.to_lowercase();
            let mut matches = sessions.iter().enumerate().filter_map(|(index, session)| {
                if !session.host_project_entries || session.module.code.private_module {
                    return None;
                }
                let entry = session.module.code.procedures.iter().position(|procedure| {
                    !procedure.private && procedure.external.is_none() && procedure.property.is_none()
                        && procedure.returns.is_some() && procedure.matches_name(&key)
                })?;
                Some((index, entry))
            });
            let target = matches.next().filter(|_| matches.next().is_none())?;
            targets.push(target);
            Some(targets.len() - 1)
        };
        enum Step {
            Call(usize),
            Operation(&'static str),
        }
        let calls = std::cell::RefCell::new(Vec::new());
        self.host.plan_evaluated_expression(
            receiver, arguments, &mut resolve,
            &mut |slot, values| calls.borrow_mut().push((Step::Call(slot), values)),
            &mut |op, values| calls.borrow_mut().push((Step::Operation(op), values)),
        ).map_err(|error| self.host_error(error))?;
        // Reconstruct dependencies before invoking any project code. Use
        // indices rather than recursive evaluation on the interpreter stack.
        enum Input {
            Literal(Value),
            Node(usize),
        }
        enum Work {
            Visit(Input),
            Apply(Step, usize),
            Select(&'static str, Vec<Input>),
        }
        let mut nodes = Vec::new();
        let mut roots = Vec::new();
        for (step, values) in calls.into_inner() {
            let mut inputs = Vec::with_capacity(values.len());
            for value in values.into_iter().rev() {
                inputs.push(match value {
                    Some(value) => Input::Literal(value),
                    None => roots.pop().ok_or_else(|| self.fail(1004, "Missing nested function result"))?,
                });
            }
            roots.push(Input::Node(nodes.len()));
            nodes.push(Some((step, inputs)));
        }
        if roots.len() > 1 {
            return Err(self.fail(1004, "Unconsumed worksheet function result"));
        }
        let Some(root) = roots.pop() else { return Ok(None) };
        let mut work = vec![Work::Visit(root)];
        let mut results = Vec::new();
        while let Some(item) = work.pop() {
            match item {
                Work::Visit(Input::Literal(value)) => results.push(value),
                Work::Visit(Input::Node(index)) => {
                    let (step, mut inputs) = nodes[index].take()
                        .ok_or_else(|| self.fail(1004, "Duplicate expression node"))?;
                    if let Step::Operation(op @ ("IF" | "CHOOSE" | "IFERROR" | "IFNA")) = step
                        && let Some(selector) = inputs.pop()
                    {
                        work.push(Work::Select(op, inputs));
                        work.push(Work::Visit(selector));
                    } else {
                        work.push(Work::Apply(step, inputs.len()));
                        work.extend(inputs.into_iter().map(Work::Visit));
                    }
                }
                Work::Select(op, mut alternatives) => {
                    let selector = results.pop().ok_or_else(|| self.fail(1004, "Missing selector"))?;
                    let count = alternatives.len();
                    let mut args = vec![selector];
                    let choice = if matches!(op, "IFNA" | "IFERROR") {
                        let check = if op == "IFNA" { "ISNA" } else { "ISERROR" };
                        let error = self.host.evaluate_operation(receiver, check, &args)
                            .map_err(|error| self.host_error(error))?;
                        if matches!(error, Value::Boolean(true)) {
                            Value::Double(1.0)
                        } else {
                            results.extend(args);
                            continue;
                        }
                    } else {
                        args.extend((1..=count).map(|n| Value::Double(n as f64)));
                        self.host.evaluate_operation(receiver, op, &args)
                            .map_err(|error| self.host_error(error))?
                    };
                    if let Value::Double(n) = choice
                        && n >= 1.0 && n <= count as f64 && n.fract() == 0.0
                    {
                        work.push(Work::Apply(Step::Operation(op), count + 1));
                        results.extend(args.into_iter().take(1));
                        let selected = count - n as usize;
                        for (index, input) in alternatives.drain(..).enumerate() {
                            work.push(Work::Visit(if index == selected { input } else { Input::Literal(Value::Empty) }));
                        }
                    } else {
                        results.push(choice);
                    }
                }
                Work::Apply(step, count) => {
                    let values = results.split_off(results.len() - count);
                    let result = match step {
                        Step::Call(slot) => {
                            let &(index, entry) = targets.get(slot)
                                .ok_or_else(|| self.fail(1004, "Invalid worksheet function binding"))?;
                            self.invoke_evaluated_function(index, entry, values.into_iter())?
                        }
                        Step::Operation(op) => self.host.evaluate_operation(receiver, op, &values)
                            .map_err(|error| self.host_error(error))?,
                    };
                    results.push(result);
                }
            }
        }
        Ok(results.pop())
    }

    fn invoke_evaluated_function(
        &mut self,
        index: usize,
        entry: usize,
        values: impl Iterator<Item = Value>,
    ) -> Result<Value, RuntimeError> {
        let code = Rc::clone(&self.sessions[index].module.code);
        let procedure = &code.procedures[entry];
        let mut args = Vec::new();
        for (position, value) in values.enumerate() {
            // A worksheet reference can bind as a Range or supply its default value.
            let scalar = procedure.parameters.get(position).is_some_and(|parameter| {
                !matches!(parameter.declaration.kind, Type::Variant | Type::Object | Type::Class(_))
            });
            args.push(match value {
                Value::Missing => Argument::Omitted,
                Value::Object(_) if scalar => Argument::Value(self.scalar(value)?),
                _ => Argument::Value(value),
            });
        }
        self.with_project_module(index, procedure, args)
    }

    fn call_host_member(
        &mut self,
        object: ObjectHandle,
        member: &str,
        arguments: &[Value],
    ) -> Result<Value, RuntimeError> {
        if member == "evaluate"
            && let Some(result) = self.evaluate_project_function(Some(object), arguments)?
        {
            return Ok(result);
        }
        if let Some((name, arguments_start)) = self.host.named_project_call(object, member, arguments)
            .map_err(|error| self.host_error(error))?
        {
            let search_addins = matches!(arguments.first(), Some(Value::Text(spec)) if !spec.contains('!'));
            let Some(arguments) = arguments.get(arguments_start..) else {
                return Err(self.fail(450, "Invalid named macro argument mapping"));
            };
            return self.invoke_named_project_call(&name, arguments, search_addins);
        }
        if let Some(procedure) = self
            .host
            .project_entry_for_member(object, member, arguments)
            .map_err(|error| self.host_error(error))?
        {
            let mut targets = self
                .sessions
                .iter()
                .enumerate()
                .filter(|(_, session)| session.host_project_entries)
                .filter_map(|(index, session)| {
                    session
                        .parameterless_sub_index(procedure)
                        .map(|entry| (index, entry))
                });
            let target = targets.next();
            if targets.next().is_some() {
                return Err(self.host_error(HostError::new(
                    1004,
                    format!("Ambiguous VBA macro: {procedure}"),
                )));
            }
            if let Some((target, entry)) = target {
                let code = Rc::clone(&self.sessions[target].module.code);
                let previous = self.host.set_auto_macro_context(true);
                let result = self.with_project_module(target, &code.procedures[entry], Vec::new());
                self.host.set_auto_macro_context(previous);
                result?;
            }
            return Ok(Value::Empty);
        }
        if member == "calculaterowmajororder" && arguments.is_empty()
            && self.calculate_project_cells(Some(object), true)?
        {
            return Ok(Value::Empty);
        }
        let value = self.host
            .member(object, member, arguments)
            .map_err(|error| self.host_error(error))?
            .ok_or_else(|| self.fail(438, format!("Object does not support member {member}")))?;
        if matches!(member, "calculate" | "calculatefull" | "calculatefullrebuild") && arguments.is_empty() {
            self.calculate_project_cells(Some(object), false)?;
        }
        Ok(value)
    }

    fn calculate_project_cells(&mut self, object: Option<ObjectHandle>, row_major: bool) -> Result<bool, RuntimeError> {
        let names = self.sessions.iter()
            .flat_map(|session| session.worksheet_functions())
            .collect::<Vec<_>>();
        if names.is_empty() && object.is_some() {
            return Ok(false);
        }
        let mut cells = match (row_major, object) {
            (true, Some(range)) => self.host.row_major_project_calculation(range, &names),
            _ => self.host.project_calculation(object, &names),
        }
            .map_err(|error| self.host_error(error))?;
        let handled = !cells.is_empty();
        while !cells.is_empty() {
            let results = cells.into_iter().enumerate().map(|(index, (sheet, formula))| {
                self.host.select_project_cell(index);
                self.tick()?;
                self.evaluate_project_function(Some(sheet), &[Value::Text(formula)])?
                    .map(|value| self.scalar(value)).transpose()
            }).collect::<Result<Vec<_>, RuntimeError>>();
            cells = match results {
                Ok(values) => self.host.finish_project_calculation(values)
                    .map_err(|error| self.host_error(error))?,
                Err(error) => {
                    self.host.finish_project_calculation(Vec::new())
                        .map_err(|cleanup| self.host_error(cleanup))?;
                    return Err(error);
                }
            };
        }
        Ok(handled)
    }

    fn invoke_named_project_call(&mut self, name: &str, values: &[Value], search_addins: bool) -> Result<Value, RuntimeError> {
        let (qualifier, name) = name.rsplit_once('.').map_or((None, name), |(module, name)| (Some(module), name));
        let name = name.to_lowercase();
        let mut matching = self.sessions.iter().enumerate()
            .filter(|(_, session)| {
                session.host_project_entries && qualifier.is_none_or(|module| {
                    session.project_name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(module))
                })
            })
            .filter_map(|(target, session)| {
                session.module.code.procedures.iter()
                    .position(|procedure| !procedure.private
                        && procedure.property.is_none()
                        && procedure.matches_name(&name))
                    .map(|entry| (target, entry))
            });
        let target = matching.next();
        let ambiguous = matching.next().is_some();
        drop(matching);
        let Some((target, entry)) = target else {
            if search_addins
                && let Some(value) = self.host.unresolved_project_call(qualifier, &name, values)
                    .map_err(|error| self.host_error(error))?
            {
                return Ok(value);
            }
            return Err(self.fail(1004, format!("Cannot run the VBA macro {name}")));
        };
        if ambiguous {
            return Err(self.fail(1004, format!("Ambiguous VBA macro: {name}")));
        }
        let code = Rc::clone(&self.sessions[target].module.code);
        let arguments = values.iter().cloned().map(|value| match value {
            Value::Missing => Argument::Omitted,
            _ => Argument::Value(value),
        }).collect();
        self.with_project_module(target, &code.procedures[entry], arguments)
    }

    fn validate_procedure_result_suffix(
        &self,
        procedure: &Procedure,
        name: &str,
    ) -> Result<(), RuntimeError> {
        if !procedure.matches_name(name) {
            return Err(self.fail(
                13,
                format!(
                    "Type-declaration character does not match {}",
                    procedure.name
                ),
            ));
        }
        Ok(())
    }

    fn with_project_module(
        &mut self,
        target: usize,
        procedure: &Procedure,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let previous = std::mem::replace(&mut self.active, target);
        let instance = self.current.take();
        let result = self.enter_procedure(procedure, arguments);
        self.active = previous;
        self.current = instance;
        result
    }

    fn set_project_member(
        &mut self,
        scope: &mut Slots,
        target: usize,
        name: &str,
        expressions: &[Expression],
        value: Value,
        mode: PropertyKind,
    ) -> Result<(), RuntimeError> {
        let module = Rc::clone(&self.sessions[target].module.code);
        let (base, suffix) = Type::identifier_suffix(name);
        let local = self.current.is_none() && target == self.active;
        if let Some(setter) = module.procedures.iter().find(|procedure| {
            procedure.name == base
                && procedure.property == Some(mode)
                && (!procedure.private || local)
        }) {
            self.validate_setter_suffix(setter, suffix)?;
            let indexes = self.arguments(scope, expressions)?;
            let arguments = self.bind_setter_arguments(setter, indexes, value)?;
            self.with_project_module(target, setter, arguments)?;
            return Ok(());
        }
        let slot = self
            .project_field(target, name)
            .ok_or_else(|| self.fail(35, format!("Writable VBA member not found: {name}")))?;
        self.write_member_field(scope, slot, expressions, value, mode)
    }

    fn write_member_field(
        &mut self,
        scope: &mut Slots,
        slot: Rc<RefCell<Variable>>,
        expressions: &[Expression],
        value: Value,
        mode: PropertyKind,
    ) -> Result<(), RuntimeError> {
        let set = mode == PropertyKind::Set;
        let object_field = slot.borrow().value.is_object();
        if object_field && (!expressions.is_empty() || !set) {
            let receiver = self.read_slot(&slot)?;
            if let Value::Instance(instance) = receiver {
                return self.write_class_default(scope, instance, expressions, value, mode);
            }
            let handle = self.object(receiver)?;
            if expressions.is_empty() {
                return self
                    .host
                    .set_member(handle, "value", &[], value)
                    .map_err(|error| self.host_error(error));
            }
            let arguments = self.evaluated_arguments(scope, expressions)?;
            return self
                .host
                .set_default_member(handle, &arguments, value)
                .map_err(|error| self.host_error(error));
        }
        if expressions.is_empty() {
            self.assign_field_slot(slot, value, set)
        } else {
            self.store_array_element(scope, &slot, expressions, value, set)
        }
    }

    fn call_qualified_project(
        &mut self,
        scope: &mut Slots,
        module: &Expression,
        name: &str,
        expressions: &[Expression],
    ) -> Result<Value, RuntimeError> {
        let target = self
            .project_module_index(scope, module, name)
            .expect("qualified standard module is indexed");
        if let Some(slot) = self.project_field(target, name) {
            if expressions.is_empty() {
                return self.read_slot(&slot);
            }
            if matches!(slot.borrow().value, Value::Array(_)) {
                let indexes = self.array_indexes(scope, expressions)?;
                return self.read_array_index(&slot, &indexes);
            }
            let receiver = self.read_slot(&slot)?;
            return self.read_indexed_value(scope, receiver, expressions);
        }
        if !expressions.is_empty()
            && self
                .project_readable_procedure(target, name)
                .is_some_and(returns_indexable_value)
        {
            let receiver = self.call_project_module(target, name, Vec::new())?;
            return self.read_indexed_value(scope, receiver, expressions);
        }
        let arguments = self.arguments(scope, expressions)?;
        self.call_project_module(target, name, arguments)
    }

    fn project_module_index(&self, scope: &Slots, object: &Expression, member: &str) -> Option<usize> {
        let Expression::Name(name) = object else {
            return None;
        };
        let target = self.project.get(name).copied()?;
        if self.host.is_document_module(name) {
            let code = &self.sessions[target].module.code;
            let (base, _) = Type::identifier_suffix(member);
            if !code.declarations.iter().any(|field| field.name == base)
                && !code.procedures.iter().any(|proc| proc.matches_name(member))
            {
                return None;
            }
        }
        let current = self.current_module();
        (name != "vba"
            && self.local_variable(scope, name).is_none()
            && !current.enums.contains_key(name)
            && !current.procedures.iter().any(|procedure| {
                procedure.matches_name(name) && readable_procedure(procedure)
            }))
        .then_some(target)
    }

    fn project_field(&self, index: usize, name: &str) -> Option<Rc<RefCell<Variable>>> {
        let (base, kind) = Type::identifier_suffix(name);
        let session = &self.sessions[index];
        let local = self.current.is_none() && index == self.active;
        session
            .module
            .code
            .declarations
            .iter()
            .find(|field| {
                field.name == base
                    && (local || field.public)
                    && kind
                        .as_ref()
                        .is_none_or(|kind| field.kind.matches_identifier_suffix(kind))
            })
            .and_then(|_| {
                session
                    .globals
                    .get(base)
                    .map(|binding| Rc::clone(&binding.slot))
            })
    }

    fn current_module(&self) -> &Rc<ModuleCode> {
        self.current
            .as_ref()
            .map_or(&self.sessions[self.active].module.code, |instance| {
                &instance.0.module.code
            })
    }

    fn enter_procedure(
        &mut self,
        procedure: &Procedure,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(self.fail(28, "VBA procedure call depth exceeded"));
        }
        let caller_frame = self.debug_frame;
        if self.debugging {
            self.next_debug_frame += 1;
            self.debug_frame = self.next_debug_frame;
            let caller = self.debug_stack.last().and(self.range);
            self.debug_stack.push(DebugCallFrame {
                procedure: procedure.name.clone(),
                module: self
                    .current
                    .as_ref()
                    .map(ClassObject::class_name)
                    .or(self.sessions[self.active].project_name.as_deref())
                    .map(str::to_owned),
                call_site: caller,
            });
            self.debug_frame_slots.push(DebugFrameSlots::default());
        }
        if self.recorder.is_some() {
            let module = self
                .current
                .as_ref()
                .map(ClassObject::class_name)
                .or(self.current_module().name.as_deref())
                .map(Rc::from);
            if let Some(recorder) = &mut self.recorder {
                recorder
                    .stack
                    .push((Rc::from(procedure.name.as_str()), module));
                recorder.record(
                    TraceKind::Call,
                    procedure.body.first().map(|statement| statement.range),
                    None,
                );
            }
        }
        self.depth += 1;
        let previous = self.range;
        let previous_handler = std::mem::take(&mut self.error_handler);
        let mut release = Vec::new();
        let result = self.call_procedure(procedure, arguments, &mut release);
        if self.debugging {
            self.debug_stack.pop();
            self.debug_frame_slots.pop();
            if let Some(debugger) = self.host.debugger() {
                debugger.frame_exited(self.debug_frame);
            }
            if self
                .debug_watch
                .as_ref()
                .is_some_and(|watch| watch.frame_id == self.debug_frame)
            {
                self.debug_watch = None;
            }
            self.debug_frame = caller_frame;
        }
        if let Some(recorder) = &mut self.recorder {
            match &result {
                Ok(_) => recorder.record(TraceKind::Return, None, None),
                Err(_) if self.ended => recorder.record(TraceKind::Return, None, None),
                Err(error) => recorder.record(TraceKind::Error(error.number), error.range, None),
            }
            recorder.stack.pop();
        }
        self.error_handler = previous_handler;
        self.depth -= 1;
        self.range = previous;
        // Locals are gone on either exit path. A failing finalizer must not
        // replace the error that already caused this procedure to unwind.
        let cleanup = if self.ended || self.debug_aborted {
            Ok(())
        } else {
            release.into_iter().try_for_each(|slot| {
                drop(slot);
                self.terminate_unreferenced()
            }).and_then(|_| self.terminate_unreferenced())
        };
        let value = result?;
        cleanup?;
        Ok(value)
    }

    fn builtin_instance_module() -> Module {
        Module { code: Rc::new(ModuleCode::default()), project_code_page: None, designer_types: Rc::default(), user_form: false }
    }

    fn create_automation_object(&mut self, arguments: &[Value]) -> Result<Value, RuntimeError> {
        let local = match arguments.get(1) {
            None | Some(Value::Missing) => true,
            Some(Value::Text(server)) => server.is_empty() || server == ".",
            _ => false,
        };
        match self.host.global("createobject", arguments) {
            Ok(Some(value)) => Ok(value),
            missing @ (Ok(None) | Err(HostError { number: 429, .. })) => {
                if local && let Some(Value::Text(class)) = arguments.first() {
                    if class.eq_ignore_ascii_case("Scripting.Dictionary") {
                        return self.initialize_instance("scripting.dictionary", Rc::from("Dictionary"), Self::builtin_instance_module(), Some(BuiltinObject::Dictionary));
                    }
                    if class.eq_ignore_ascii_case("VBScript.RegExp") || class.eq_ignore_ascii_case("VBScript.RegExp.55") {
                        return self.new_regexp_object(regexp::Object::regexp());
                    }
                }
                Err(missing.err().map_or_else(|| self.fail(429, "The host cannot create this Automation class"), |error| self.host_error(error)))
            }
            Err(error) => Err(self.host_error(error)),
        }
    }

    fn new_instance(&mut self, name: &str) -> Result<Value, RuntimeError> {
        let session = &self.sessions[self.active];
        let user_class = session.classes.get(name).cloned();
        let collection = user_class.is_none() && matches!(name, "collection" | "vba.collection");
        let (type_name, module) = if let Some(class) = user_class {
            (class.name, class.module)
        } else if collection {
            (Rc::from("Collection"), Self::builtin_instance_module())
        } else if let Some(binding) = session.automation.get(name) {
            if binding.program_id.is_empty() {
                return Err(self.fail(429, "This Automation type does not support creation"));
            }
            let program_id = Value::Text(binding.program_id.clone());
            let value = self.create_automation_object(&[program_id])?;
            return self.coerce(value, &Type::Class(name.into()));
        } else {
            return Err(self.fail(35, format!("Unknown VBA class {name}")));
        };
        self.initialize_instance(if collection { "collection" } else { name }, type_name, module, collection.then_some(BuiltinObject::Collection))
    }

    fn initialize_instance(&mut self, name: &str, type_name: Rc<str>, module: Module, builtin: Option<BuiltinObject>) -> Result<Value, RuntimeError> {
        let session = &mut self.sessions[self.active];
        if session.objects.len() >= MAX_CLASS_INSTANCES {
            session
                .objects
                .retain(|instance| instance.strong_count() > 0);
        }
        if session.objects.len() >= MAX_CLASS_INSTANCES {
            return Err(self.fail(28, "VBA class instance limit exceeded"));
        }
        let mut fields = Slots::new();
        for declaration in &module.code.declarations {
            declare(&mut fields, declaration)?;
        }
        let instance = ClassObject(Rc::new(ClassInstance {
            class_name: name.into(),
            type_name,
            module: module.clone(),
            fields: RefCell::new(fields),
            collection: matches!(builtin, Some(BuiltinObject::Collection)).then(RefCell::default),
            dictionary: matches!(builtin, Some(BuiltinObject::Dictionary)).then(RefCell::default),
            user_forms_collection: matches!(builtin, Some(BuiltinObject::UserForms)),
            err_object: matches!(builtin, Some(BuiltinObject::ErrObject)),
            regexp: if let Some(BuiltinObject::RegExp(regexp)) = builtin { Some(regexp) } else { None },
            form_state: module.user_form.then(|| std::cell::Cell::new(user_forms::State::Unloaded)),
            form_load_order: Default::default(),
            form_host_lifetime: RefCell::default(),
            statics: RefCell::new(BTreeMap::new()),
            owner: Rc::clone(&session.identity),
        }), None);
        session.objects.push(Rc::downgrade(&instance.0));
        if module.user_form {
            self.load_user_form(instance.clone())?;
        } else if let Some(initializer) = lifecycle_handler(&module.code, "class_initialize") {
            self.call_on_instance(instance.clone(), initializer, Vec::new())?;
        }
        if !module.user_form && lifecycle_handler(&instance.0.module.code, "class_terminate").is_some() {
            self.sessions[self.active].finalizers.push(instance.clone());
            self.finalizer_sessions.insert(self.active);
        }
        Ok(Value::Instance(instance))
    }

    fn terminate_unreferenced(&mut self) -> Result<(), RuntimeError> {
        if self.finalizing || self.finalizer_sessions.is_empty() {
            return Ok(());
        }
        self.finalizing = true;
        let result = self.drain_finalizers();
        self.finalizing = false;
        result
    }

    fn drain_finalizers(&mut self) -> Result<(), RuntimeError> {
        loop {
            let unreferenced = std::iter::once(self.active)
                .chain(
                    self.finalizer_sessions
                        .iter()
                        .copied()
                        .filter(|&index| index != self.active),
                )
                .find_map(|owner| {
                    self.sessions[owner]
                        .finalizers
                        .iter()
                        .rposition(|object| Rc::strong_count(&object.0) == 1)
                        .map(|index| (owner, index))
                });
            let Some((owner, index)) = unreferenced else {
                return Ok(());
            };
            self.tick()?;
            let finalizers = &mut self.sessions[owner].finalizers;
            let instance = finalizers.remove(index);
            if finalizers.is_empty() {
                self.finalizer_sessions.remove(&owner);
            }
            let code = Rc::clone(&instance.0.module.code);
            if let Some(handler) = lifecycle_handler(&code, "class_terminate") {
                self.call_on_instance(instance, handler, Vec::new())?;
            }
        }
    }

    fn instance_session(&self, instance: &ClassObject) -> Result<usize, RuntimeError> {
        if Rc::ptr_eq(&self.sessions[self.active].identity, &instance.0.owner) {
            return Ok(self.active);
        }
        self.sessions
            .iter()
            .position(|session| Rc::ptr_eq(&session.identity, &instance.0.owner))
            .ok_or_else(|| self.fail(91, "The VBA object belongs to a different project"))
    }

    fn class_field(
        &self,
        instance: &ClassObject,
        name: &str,
    ) -> Result<Option<Rc<RefCell<Variable>>>, RuntimeError> {
        self.instance_session(instance)?;
        if instance.1.is_some() {
            return Ok(None);
        }
        let (base, kind) = Type::identifier_suffix(name);
        let field = instance
            .0
            .module
            .code
            .declarations
            .iter()
            .find(|field| field.name == base);
        if let Some(field) = field.filter(|field| {
            field.public || Rc::ptr_eq(self.current_module(), &instance.0.module.code)
        }) {
            if kind
                .as_ref()
                .is_some_and(|kind| !field.kind.matches_identifier_suffix(kind))
            {
                return Err(self.fail(
                    13,
                    format!("Type-declaration character does not match {base}"),
                ));
            }
            Ok(instance
                .0
                .fields
                .borrow()
                .get(base)
                .map(|binding| Rc::clone(&binding.slot)))
        } else {
            Ok(None)
        }
    }

    fn call_on_instance(
        &mut self,
        instance: ClassObject,
        procedure: &Procedure,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let owner = self.instance_session(&instance)?;
        let previous_session = std::mem::replace(&mut self.active, owner);
        let previous = self.current.replace(ClassObject(instance.0, None));
        let result = self.enter_procedure(procedure, arguments);
        self.current = previous;
        self.active = previous_session;
        result
    }

    fn event_connections(&self, source: &Value, event: &str) -> Vec<EventConnection> {
        let mut connections = Vec::new();
        let mut append = |fields: &Slots, module: &ModuleCode, sink: &dyn Fn() -> EventSink| {
            for declaration in module.declarations.iter().filter(|field| field.with_events) {
                let field = &declaration.name;
                let Some(variable) = fields.get(field) else { continue };
                let variable = variable.slot.borrow();
                if &variable.value != source {
                    continue;
                }
                let Some(order) = variable.event_connection.filter(|order| *order != 0) else { continue };
                let handler = format!("{field}_{event}");
                if module.procedures.iter().any(|procedure| procedure.name == handler) {
                    connections.push(EventConnection { order, sink: sink(), field: field.clone(), handler });
                }
            }
        };
        for (index, session) in self.sessions.iter().enumerate() {
            append(&session.globals, &session.module.code, &|| EventSink::Module(index));
            for instance in session.objects.iter().filter_map(Weak::upgrade) {
                append(&instance.fields.borrow(), &instance.module.code, &|| {
                    EventSink::Class(Rc::downgrade(&instance))
                });
            }
        }
        connections.sort_unstable_by_key(|connection| connection.order);
        connections
    }

    fn invoke_event_handlers(
        &mut self,
        source: &Value,
        event: &str,
        arguments: EventArguments<'_>,
    ) -> Result<(), RuntimeError> {
        let linked = |fields: &Slots, connection: &EventConnection| {
            fields.get(&connection.field).is_some_and(|binding| {
                let variable = binding.slot.borrow();
                variable.event_connection == Some(connection.order) && &variable.value == source
            })
        };
        for connection in self.event_connections(source, event) {
            self.tick()?;
            let (target, instance, code) = match &connection.sink {
                EventSink::Module(index) if linked(&self.sessions[*index].globals, &connection) =>
                    (*index, None, Rc::clone(&self.sessions[*index].module.code)),
                EventSink::Module(_) => continue,
                EventSink::Class(instance) => {
                    let Some(instance) = instance.upgrade().map(|instance| ClassObject(instance, None)) else { continue };
                    if !linked(&instance.0.fields.borrow(), &connection) {
                        continue;
                    }
                    (self.instance_session(&instance)?, Some(instance.clone()), Rc::clone(&instance.0.module.code))
                }
            };
            let handler = code.procedures.iter().find(|procedure| procedure.name == connection.handler)
                .expect("event handler is taken from the same module");
            let signature_matches = match arguments {
                EventArguments::Vba(parameters, _) => handler.matches_event_signature(parameters),
                EventArguments::Host { values, writable } => {
                    handler.returns.is_none() && handler.property.is_none()
                        && handler.param_array.is_none() && handler.parameters.len() == values.len()
                        && handler.parameters.iter().enumerate().all(|(index, parameter)| {
                            if let Some((writable, slot)) = writable && index == writable {
                                !parameter.by_value && parameter.declaration.kind == slot.borrow().kind
                                    && parameter.default.is_none()
                            } else {
                                parameter.by_value && parameter.default.is_none()
                            }
                        })
                }
            };
            if !signature_matches {
                return Err(self.fail(450, format!("Event handler signature does not match: {}", connection.handler)));
            }
            let arguments = match arguments {
                EventArguments::Vba(parameters, bindings) => parameters.iter().map(|parameter| {
                    let binding = &bindings[&parameter.declaration.name];
                    if parameter.by_value {
                        Argument::Value(binding.slot.borrow().read())
                    } else {
                        Argument::Variable(binding.clone())
                    }
                }).collect(),
                EventArguments::Host { values, writable } => values.iter().enumerate().map(|(index, value)| {
                    if let Some((writable, slot)) = writable && index == writable {
                        Argument::Variable(Binding::from(Rc::clone(slot)))
                    } else {
                        Argument::Value(value.clone())
                    }
                }).collect(),
            };
            let previous = std::mem::replace(&mut self.active, target);
            let receiver = std::mem::replace(&mut self.current, instance);
            let with_objects = std::mem::take(&mut self.with_objects);
            let result = self.enter_procedure(handler, arguments);
            self.with_objects = with_objects;
            self.current = receiver;
            self.active = previous;
            result?;
            if self.ended || self.debug_aborted {
                break;
            }
        }
        Ok(())
    }

    fn raise_event(
        &mut self,
        scope: &mut Slots,
        name: &str,
        items: &[Expression],
    ) -> Result<(), RuntimeError> {
        // limit-ok: argument count bounded by parsed VBA RaiseEvent syntax
        let source = self.current.clone().map(Value::Instance)
            .ok_or_else(|| self.fail(35, "RaiseEvent requires a class instance"))?;
        let code = Rc::clone(self.current_module());
        let parameters = code.events.get(name)
            .ok_or_else(|| self.fail(35, format!("Event is not declared: {name}")))?;
        if items.len() != parameters.len() {
            return Err(self.fail(450, format!("Wrong argument count for event {name}")));
        }
        let mut receivers = Vec::new();
        let mut arguments = Vec::with_capacity(items.len());
        for (expression, parameter) in items.iter().zip(parameters) {
            if matches!(expression, Expression::NamedArgument(..) | Expression::Omitted) {
                return Err(self.fail(448, "RaiseEvent requires positional arguments"));
            }
            let argument = self.argument(scope, expression)?;
            arguments.push(if parameter.by_value {
                Argument::Value(self.read_argument(argument)?)
            } else {
                self.bind_reference_argument(argument, &mut receivers)?
            });
        }
        let bound = self.bind_callable_scope(name, parameters, None, None, arguments)?;
        self.invoke_event_handlers(&source, name, EventArguments::Vba(parameters, &bound.variables))?;
        for (destination, local) in bound.object_copybacks {
            let mut destination = destination.borrow_mut();
            let value = self.coerce(local.borrow().read(), &destination.kind)?;
            destination.write(value).map_err(|fault| self.fault(fault))?;
        }
        Ok(())
    }

    fn collection_member(
        &mut self,
        entries: &RefCell<Vec<CollectionEntry>>,
        member: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        const MAX_COLLECTION_ITEMS: usize = 65_536;
        let key_position = |engine: &Self, entries: &[CollectionEntry], key: &Value| {
            entries.iter().position(|entry| {
                entry
                    .key
                    .as_ref()
                    .is_some_and(|existing| match (existing, key) {
                        (Value::Text(left), Value::Text(right)) => {
                            crate::collation::compare(left, right, Some(&engine.collator)).is_eq()
                        }
                        _ => existing.string_bytes() == key.string_bytes(),
                    })
            })
        };
        let index = |engine: &Self, entries: &[CollectionEntry], selector: Value| {
            let position = match selector {
                key if key.is_string() => key_position(engine, entries, &key),
                value => {
                    let Value::Long(position) = engine.coerce(value, &Type::Long)? else {
                        unreachable!()
                    };
                    usize::try_from(i64::from(position) - 1)
                        .ok()
                        .filter(|&index| index < entries.len())
                }
            };
            position.ok_or_else(|| engine.fail(5, "Collection index or key is unavailable"))
        };
        match member {
            "add" => {
                let [Some(value), key, before, after] =
                    self.bind_intrinsic_arguments(arguments, &["item", "key", "before", "after"])?
                else {
                    return Err(self.fail(449, "Collection.Add requires an item"));
                };
                if before.is_some() && after.is_some() {
                    return Err(self.fail(5, "Specify either Before or After"));
                }
                let key = key
                    .map(|key| self.scalar(key))
                    .transpose()?
                    .map(|key| self.coerce(key, &Type::String))
                    .transpose()?;
                let before = before.map(|value| self.scalar(value)).transpose()?;
                let after = after.map(|value| self.scalar(value)).transpose()?;
                let mut entries = entries.borrow_mut();
                if key
                    .as_ref()
                    .is_some_and(|key| key_position(self, &entries, key).is_some())
                {
                    return Err(self.fail(457, self.builtin_error_description(457)));
                }
                if entries.len() >= MAX_COLLECTION_ITEMS {
                    return Err(self.fail(28, "VBA Collection item limit exceeded"));
                }
                let position = match (before, after) {
                    (Some(before), None) => index(self, &entries, before)?,
                    (None, Some(after)) => index(self, &entries, after)? + 1,
                    _ => entries.len(),
                };
                entries.insert(position, CollectionEntry { key, value });
                Ok(Value::Empty)
            }
            "item" | "remove" => {
                let [Some(selector)] = self.bind_intrinsic_arguments(arguments, &["index"])? else {
                    return Err(self.fail(449, "Collection item index is required"));
                };
                let selector = self.scalar(selector)?;
                let mut entries = entries.borrow_mut();
                let position = index(self, &entries, selector)?;
                if member == "remove" {
                    entries.remove(position);
                    drop(entries);
                    self.terminate_unreferenced()?;
                    Ok(Value::Empty)
                } else {
                    Ok(entries[position].value.clone())
                }
            }
            "count" if arguments.is_empty() => Ok(Value::Long(entries.borrow().len() as i32)),
            "count" => Err(self.fail(450, "Collection.Count takes no arguments")),
            _ => Err(self.fail(438, format!("Collection does not expose member {member}"))),
        }
    }

    fn class_member(
        &mut self,
        scope: &mut Slots,
        instance: ClassObject,
        name: &str,
        expressions: &[Expression],
    ) -> Result<Argument, RuntimeError> {
        self.instance_session(&instance)?;
        if instance.0.err_object {
            if name == "raise" {
                let args = self.raise_arguments(scope, expressions)?;
                return Err(self.raise_error(&args)?);
            }
            if !expressions.is_empty() {
                return Err(self.fail(450, format!("Wrong argument count for Err.{name}")));
            }
            return self.read_err_member(name).map(Argument::Value);
        }
        if instance.0.user_forms_collection {
            let arguments = self.arguments(scope, expressions)?;
            return self.invoke_user_forms_member(name, arguments).map(Argument::Value);
        }
        if instance.0.form_state.is_some() {
            self.load_user_form(instance.clone())?;
        }
        if let Some(entries) = &instance.0.collection {
            let arguments = self.arguments(scope, expressions)?;
            return self
                .collection_member(entries, name, arguments)
                .map(Argument::Value);
        }
        if let Some(dictionary) = &instance.0.dictionary {
            let arguments = self.arguments(scope, expressions)?;
            return self.dictionary_member(dictionary, name, arguments).map(Argument::Value);
        }
        if let Some(regexp) = &instance.0.regexp {
            let arguments = self.arguments(scope, expressions)?;
            return self.regexp_member(regexp, name, arguments).map(Argument::Value);
        }
        let module = Rc::clone(&instance.0.module.code);
        let interface = instance.1.clone();
        let mut prototype = None;
        let procedure = if let Some(interface) = &interface {
            let (base, _) = Type::identifier_suffix(name);
            prototype = interface.module.procedures.iter().find(|procedure| {
                procedure.matches_name(name) && readable_procedure(procedure) && !procedure.private
            });
            let implementation = interface.implementation(base);
            (prototype.is_some() || interface.exposes_field(base)).then(|| {
                module.procedures.iter().find(|procedure| {
                    procedure.name == implementation && readable_procedure(procedure)
                })
            }).flatten()
        } else {
            module.procedures.iter().find(|proc| {
                proc.matches_name(name) && readable_procedure(proc)
                    && (!proc.private || Rc::ptr_eq(self.current_module(), &module))
            })
        };
        if let Some(procedure) = procedure {
            if !expressions.is_empty() && returns_indexable_value(procedure) {
                let receiver = self.call_on_instance(instance, procedure, Vec::new())?;
                return self.read_indexed_value(scope, receiver, expressions).map(Argument::Value);
            }
            let mut arguments = self.arguments(scope, expressions)?;
            if let Some(prototype) = prototype {
                arguments = self.bind_named(arguments, &prototype.parameters)?;
            }
            return self.call_on_instance(instance, procedure, arguments).map(Argument::Value);
        }
        if let Some(slot) = self.class_field(&instance, name)? {
            if expressions.is_empty() {
                return Ok(Argument::Field(slot, instance));
            }
            if matches!(slot.borrow().value, Value::Array(_)) {
                return self.array_element_argument(scope, slot, expressions, Some(instance));
            }
            if slot.borrow().value.is_object() {
                let receiver = self.read_slot(&slot)?;
                return self
                    .read_indexed_value(scope, receiver, expressions)
                    .map(Argument::Value);
            }
        }
        if instance.0.form_state.is_some() && interface.is_none() {
            let arguments = self.arguments(scope, expressions)?;
            if let Some(value) = self.invoke_designer_member(instance, name, arguments)? {
                return Ok(Argument::Value(value));
            }
        }
        Err(self.fail(438, format!("Class does not expose member {name}")))
    }

    fn read_class_default(
        &mut self,
        instance: ClassObject,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        self.instance_session(&instance)?;
        if instance.0.err_object {
            if !arguments.is_empty() {
                return Err(self.fail(450, "Err.Number takes no arguments"));
            }
            return Ok(self.error_number());
        }
        if instance.0.user_forms_collection {
            return self.invoke_user_forms_member("item", arguments);
        }
        if instance.0.form_state.is_some() && instance.1.is_none() {
            self.load_user_form(instance.clone())?;
            let value = self.read_designer_member(instance.0.form_load_order.get(), "controls", arguments)?;
            return value.ok_or_else(|| self.fail(438, "The UserForm has no readable default member"));
        }
        if let Some(entries) = &instance.0.collection {
            return self.collection_member(entries, "item", arguments);
        }
        if let Some(dictionary) = &instance.0.dictionary {
            return self.dictionary_member(dictionary, "item", arguments);
        }
        if let Some(regexp) = &instance.0.regexp {
            return self.regexp_default(regexp, arguments);
        }
        let module = Rc::clone(&instance.0.module.code);
        let interface = instance.1.clone();
        let getter = if let Some(interface) = &interface {
            interface.module.default_getter().and_then(|prototype| {
                let implementation = interface.implementation(&prototype.name);
                module.procedures.iter().find(|procedure| {
                    procedure.name == implementation && procedure.property == prototype.property
                })
            })
        } else {
            module.default_getter()
        }.ok_or_else(|| self.fail(438, "This class has no readable default member"))?;
        self.call_on_instance(instance, getter, arguments)
    }

    fn read_indexed_value(
        &mut self,
        scope: &mut Slots,
        receiver: Value,
        expressions: &[Expression],
    ) -> Result<Value, RuntimeError> {
        match receiver {
            Value::Array(array) => {
                let indexes = self.array_indexes(scope, expressions)?;
                array.get(&indexes).map_err(|fault| self.fault(fault))
            }
            Value::Instance(instance) => {
                let arguments = self.arguments(scope, expressions)?;
                self.read_class_default(instance, arguments)
            }
            Value::Object(handle) => {
                let plan = self.plan_host_arguments(handle, "item", expressions)?;
                let arguments = self.evaluate_host_arguments(scope, plan)?;
                self.host
                    .default_member(handle, &arguments)
                    .map_err(|error| self.host_error(error))?
                    .ok_or_else(|| self.fail(438, "Object has no indexed default member"))
            }
            Value::Nothing => Err(self.fail(91, "Object variable not set")),
            _ => Err(self.fail(13, "Expected an array or indexed object")),
        }
    }

    fn write_class_default(
        &mut self,
        scope: &mut Slots,
        instance: ClassObject,
        indexes: &[Expression],
        value: Value,
        mode: PropertyKind,
    ) -> Result<(), RuntimeError> {
        self.instance_session(&instance)?;
        if instance.0.err_object {
            return self.set_class_member(scope, instance, "number", indexes, value, mode);
        }
        if let Some(dictionary) = &instance.0.dictionary {
            let arguments = self.arguments(scope, indexes)?;
            return self.set_dictionary_member(dictionary, "item", arguments, value);
        }
        let module = Rc::clone(&instance.0.module.code);
        if let Some(interface) = &instance.1 {
            let name = interface.module.default_member()
                .filter(|name| interface.module.procedures.iter().any(|procedure| {
                    procedure.name == *name && !procedure.private && procedure.property == Some(mode)
                }))
                .ok_or_else(|| self.fail(438, "This class has no matching default property setter"))?
                .to_owned();
            return self.set_class_member(scope, instance, &name, indexes, value, mode);
        }
        let setter = module.default_member().and_then(|name| {
            module.procedures.iter().find(|procedure| {
                procedure.name == name && !procedure.private && procedure.property == Some(mode)
            })
        }).ok_or_else(|| self.fail(438, "This class has no matching default property setter"))?;
        let indexes = self.arguments(scope, indexes)?;
        self.invoke_class_setter(instance, setter, indexes, value)?;
        Ok(())
    }

    fn is_vba_library_root(
        &self,
        scope: &Slots,
        receiver: &Expression,
    ) -> Result<bool, RuntimeError> {
        Ok(
            matches!(receiver, Expression::Name(library) if library == "vba")
                && self.variable(scope, "vba")?.is_none()
                && !self.current_module().enums.contains_key("vba")
                && self.project_enum("vba")?.is_none(),
        )
    }

    fn vba_standard_module(
        &self,
        scope: &Slots,
        receiver: &Expression,
    ) -> Result<Option<VbaModule>, RuntimeError> {
        let (name, module) = match receiver {
            Expression::Name(module) if !self.project.contains_key(module) => {
                (module.as_str(), VbaModule::named(module))
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if arguments.is_empty()
                && matches!(object.as_ref(), Expression::Name(project) if project == "vba") =>
            {
                ("vba", VbaModule::named(name))
            }
            _ => return Ok(None),
        };
        let Some(module) = module else {
            return Ok(None);
        };
        let available = self.variable(scope, name)?.is_none()
            && !self.current_module().enums.contains_key(name)
            && self.project_enum(name)?.is_none()
            && (name == "vba" || self.simple_procedure(name, false)?.is_none());
        Ok(available.then_some(module))
    }

    fn calendar_value(&self, arguments: &[Expression]) -> Result<Value, RuntimeError> {
        if !arguments.is_empty() {
            return Err(self.fail(450, "VBA Calendar does not take arguments"));
        }
        Ok(Value::Integer(i16::from(self.regional.hijri.is_some())))
    }

    fn set_calendar(&mut self, value: Value) -> Result<(), RuntimeError> {
        let Value::Integer(setting) = self.coerce(value, &Type::Integer)? else {
            unreachable!()
        };
        if !matches!(setting, 0 | 1) {
            return Err(self.fail(5, "Invalid VBA calendar"));
        }
        self.regional.set_hijri(setting == 1);
        for session in &mut self.sessions {
            session.hijri_calendar = Some(setting == 1);
        }
        Ok(())
    }

    fn object_member_argument(
        &mut self,
        scope: &mut Slots,
        object: &Expression,
        name: &str,
        arguments: &[Expression],
    ) -> Result<Argument, RuntimeError> {
        if matches!(self.declared_type(scope, object), Some(Type::Record(_))) {
            return self.record_member(scope, object, name, arguments);
        }
        if let Some(module) = self.vba_standard_module(scope, object)? {
            if module == VbaModule::DateTime && name == "calendar" {
                return self.calendar_value(arguments).map(Argument::Value);
            }
            let intrinsic = module.intrinsic(name).ok_or_else(|| {
                self.fail(35, format!("Unknown VBA {} member {name}", module.name()))
            })?;
            let arguments = self.arguments(scope, arguments)?;
            return self
                .intrinsic(name, intrinsic, arguments)
                .map(Argument::Value);
        }
        if let Expression::Name(library) = object
            && self.variable(scope, library)?.is_none()
            && let Some(value) = crate::value::builtin_qualified_constant(library, name)
                .or_else(|| self.host.library_constant(library, name))
        {
            if !arguments.is_empty() {
                return Err(self.fail(450, "A library constant does not take arguments"));
            }
            return Ok(Argument::Value(value));
        }
        if let Expression::Member {
            object: library,
            name: enumeration,
            arguments: indices,
        } = object
            && indices.is_empty()
            && let Expression::Name(library) = library.as_ref()
            && let Some(value) = (library == "vba")
                .then(|| crate::value::builtin_qualified_constant(enumeration, name))
                .flatten()
                .or_else(|| self.host.library_enum_constant(library, enumeration, name))
            && self.variable(scope, library)?.is_none()
            && !self.project.contains_key(library)
            && !self.current_module().enums.contains_key(library)
            && self.project_enum(library)?.is_none()
        {
            if !arguments.is_empty() {
                return Err(self.fail(450, "A library constant does not take arguments"));
            }
            return Ok(Argument::Value(value));
        }
        let qualifier = match object {
            Expression::Name(root) => Some((root.as_str(), None)),
            Expression::Member { object, name, arguments } if arguments.is_empty() => {
                if let Expression::Name(root) = object.as_ref() {
                    Some((root.as_str(), Some(name.as_str())))
                } else { None }
            }
            _ => None,
        };
        if let Some((root, module)) = qualifier
            && self.host.has_library_function(root, module, name)
            && self.variable(scope, root)?.is_none()
            && !self.project.contains_key(root)
            && !self.current_module().enums.contains_key(root)
            && self.project_enum(root)?.is_none()
        {
            let arguments = self.arguments(scope, arguments)?;
            return self.call_host_global(name, arguments).map(Argument::Value);
        }
        let receiver = self.evaluate(scope, object)?;
        if let Value::Instance(instance) = receiver {
            self.class_member(scope, instance, name, arguments)
        } else {
            let handle = self.object(receiver)?;
            self.read_host_member(scope, handle, name, arguments)
                .map(Argument::Value)
        }
    }

    fn call_procedure(
        &mut self,
        procedure: &Procedure,
        arguments: Vec<Argument>,
        release: &mut Vec<Binding>,
    ) -> Result<Value, RuntimeError> {
        let ProcedureScope {
            field_receivers: _field_receivers,
            object_copybacks,
            variables: mut scope,
        } = self.bind_procedure_scope(procedure, arguments)?;
        if let Some(external) = &procedure.external {
            if procedure.param_array.is_some() || !object_copybacks.is_empty() {
                return Err(self.fail(49, "Unsupported native procedure calling convention"));
            }
            let mut values = procedure.parameters.iter().map(|parameter| {
                scope[&parameter.declaration.name].slot.borrow().read()
            }).collect::<Vec<_>>();
            let by_ref = procedure.parameters.iter().map(|parameter| !parameter.by_value)
                .collect::<Vec<_>>();
            let (answer, last_error) = self.host.call_declared_procedure(
                &external.library, &external.entry, &mut values, &by_ref,
            ).map_err(|error| self.host_error(error))?;
            self.last_dll_error = last_error;
            let answer = match &procedure.returns {
                Some(kind) => self.coerce(answer, kind)?,
                None => Value::Empty,
            };
            let mut updates = Vec::new();
            for ((parameter, value), by_ref) in procedure.parameters.iter().zip(values).zip(by_ref) {
                if by_ref {
                    let binding = &scope[&parameter.declaration.name];
                    updates.push((binding, self.coerce(value, &parameter.declaration.kind)?));
                }
            }
            for (binding, value) in updates {
                binding.slot.borrow_mut().write(value).map_err(|fault| self.fault(fault))?;
            }
            return Ok(answer);
        }
        if let Some(instance) = &self.current {
            let mut statics = instance.0.statics.borrow_mut();
            let locals = statics
                .entry((procedure.name.clone(), procedure.property))
                .or_default();
            declare_locals(&mut scope, locals, &procedure.body)?;
        } else {
            let statics = self.sessions[self.active]
                .statics
                .entry((procedure.name.clone(), procedure.property))
                .or_default();
            declare_locals(&mut scope, statics, &procedure.body)?;
        }
        self.declare_redim_locals(&mut scope, &procedure.body)?;
        let execution = ProcedureExecution {
            name: &procedure.name,
            statements: &procedure.body,
            numbered_lines: &procedure.numbered_lines,
            with_base: self.with_objects.len(),
            for_bounds: RefCell::default(),
            for_each: RefCell::default(),
            with_receivers: RefCell::default(),
            gosub_depth: std::cell::Cell::default(),
        };
        let result = self.execute_block(&mut scope, &procedure.body, &execution, BlockEntry::Start).and_then(|_| {
            for (destination, local) in object_copybacks {
                let mut destination = destination.borrow_mut();
                let value = self.coerce(local.borrow().read(), &destination.kind)?;
                destination
                    .write(value)
                    .map_err(|fault| self.fault(fault))?;
            }
            Ok(procedure
                .returns
                .as_ref()
                .and_then(|_| scope.get(&procedure.name))
                .map_or(Value::Empty, |binding| binding.slot.borrow().read()))
        });
        if !self.finalizer_sessions.is_empty() && !self.ended && !self.debug_aborted {
            let code_page = self.sessions[self.active].module.project_code_page
                .unwrap_or_else(|| self.host.ansi_code_page());
            *release = procedure_release_order(procedure, &mut scope, code_page)?;
        }
        result
    }

    fn bind_procedure_scope(
        &mut self,
        procedure: &Procedure,
        arguments: Vec<Argument>,
    ) -> Result<ProcedureScope, RuntimeError> {
        self.bind_callable_scope(
            &procedure.name, &procedure.parameters, procedure.param_array.as_ref(),
            procedure.returns.as_ref(), arguments,
        )
    }

    fn bind_callable_scope(
        &mut self,
        name: &str,
        parameters: &[Parameter],
        param_array: Option<&Declaration>,
        returns: Option<&Type>,
        mut arguments: Vec<Argument>,
    ) -> Result<ProcedureScope, RuntimeError> {
        let trailing = self.split_param_array(
            &mut arguments,
            parameters.len(),
            param_array.is_some(),
        )?;
        let arguments = self.bind_named(arguments, parameters)?;
        if arguments.len() > parameters.len()
            || (self.depth == 1
                && parameters[arguments.len()..]
                    .iter()
                    .any(|parameter| parameter.default.is_none()))
        {
            return Err(self.fail(450, format!("Wrong argument count for {name}")));
        }
        let mut field_receivers = Vec::new();
        let mut object_copybacks = Vec::new();
        let mut scope = Slots::new();
        if let Some(kind) = returns {
            scope.insert(
                name.to_owned(),
                new_slot(kind.clone(), Value::default_for(kind)).into(),
            );
        }
        let mut arguments = arguments.into_iter();
        for parameter in parameters {
            let Declaration { name, kind, .. } = &parameter.declaration;
            let argument = arguments.next().unwrap_or(Argument::Unmapped);
            let argument = if parameter.by_value {
                argument
            } else {
                self.bind_reference_argument(argument, &mut field_receivers)?
            };
            let actual = match argument {
                Argument::Omitted | Argument::Unmapped => {
                    let value = parameter.default.clone().ok_or_else(|| {
                        if matches!(argument, Argument::Omitted) {
                            self.fail(448, format!("Required positional argument omitted: {name}"))
                        } else {
                            self.fail(449, format!("Argument is not optional: {name}"))
                        }
                    })?;
                    new_slot(kind.clone(), value).into()
                }
                Argument::Variable(variable)
                    if !parameter.by_value && !variable.slot.borrow().read_only =>
                {
                    let actual_kind = variable.declared_kind();
                    match (kind, &actual_kind) {
                        (Type::Variant, _) => Binding {
                            variant_reference: true,
                            ..variable
                        },
                        (Type::String, Type::FixedString(_)) => variable,
                        (Type::Array(expected, _), Type::Array(actual, _))
                            if expected == actual =>
                        {
                            variable
                        }
                        (expected, actual) if expected == actual => variable,
                        (Type::Object | Type::Class(_), Type::Object | Type::Class(_)) => {
                            let value = self.read_slot(&variable.slot)?;
                            let local = new_slot(kind.clone(), self.coerce(value, kind)?);
                            object_copybacks.push((variable.slot, Rc::clone(&local)));
                            local.into()
                        }
                        _ => {
                            return Err(
                                self.fail(13, format!("ByRef argument type mismatch: {name}"))
                            );
                        }
                    }
                }
                Argument::Variable(Binding { slot: variable, .. })
                | Argument::Field(variable, _) => {
                    let value = self.read_slot(&variable)?;
                    new_slot(kind.clone(), self.coerce(value, kind)?).into()
                }
                Argument::Value(value) | Argument::Element { value, .. } => {
                    new_slot(kind.clone(), self.coerce(value, kind)?).into()
                }
                Argument::Named(..) => unreachable!(),
            };
            if scope.insert(name.clone(), actual).is_some() {
                return Err(self.fail(35, format!("Duplicate parameter {name}")));
            }
        }
        if let Some(parameter) = param_array {
            self.bind_param_array(&mut scope, parameter, trailing, &mut field_receivers)?;
        }
        Ok(ProcedureScope {
            variables: scope,
            field_receivers,
            object_copybacks,
        })
    }

    fn split_param_array(
        &self,
        arguments: &mut Vec<Argument>,
        positional_count: usize,
        variadic: bool,
    ) -> Result<Vec<Argument>, RuntimeError> {
        if !variadic {
            return Ok(Vec::new());
        }
        if arguments
            .iter()
            .any(|argument| matches!(argument, Argument::Named(..)))
        {
            return Err(self.fail(
                448,
                "A procedure with ParamArray requires positional arguments",
            ));
        }
        Ok(if arguments.len() > positional_count {
            arguments.split_off(positional_count)
        } else {
            Vec::new()
        })
    }

    fn bind_param_array(
        &mut self,
        scope: &mut Slots,
        parameter: &Declaration,
        trailing: Vec<Argument>,
        field_receivers: &mut Vec<ClassObject>,
    ) -> Result<(), RuntimeError> {
        let entries: Vec<_> = trailing
            .into_iter()
            .map(
                |argument| match self.bind_reference_argument(argument, field_receivers)? {
                    Argument::Variable(Binding { slot, .. }) if !slot.borrow().read_only => {
                        Ok(slot)
                    }
                    argument => self
                        .read_argument(argument)
                        .map(|value| new_slot(Type::Variant, value)),
                },
            )
            .collect::<Result<_, _>>()?;
        let slot = Rc::new(RefCell::new(Variable {
            kind: parameter.kind.clone(),
            value: Value::default_for(&parameter.kind),
            read_only: true,
            auto_new: false,
            event_connection: None,
            param_entries: Some(entries),
            array_locks: 0,
            array_iterations: 0,
            element: None,
            record_field: None,
            record_aliases: BTreeMap::new(),
        }));
        if scope.insert(parameter.name.clone(), slot.into()).is_some() {
            return Err(self.fail(35, format!("Duplicate parameter {}", parameter.name)));
        }
        Ok(())
    }

    fn bind_named(
        &self,
        arguments: Vec<Argument>,
        parameters: &[crate::syntax::Parameter],
    ) -> Result<Vec<Argument>, RuntimeError> {
        if !arguments
            .iter()
            .any(|arg| matches!(arg, Argument::Named(..)))
        {
            return Ok(arguments);
        }
        let mut bound: Vec<_> = (0..parameters.len()).map(|_| None).collect();
        let mut has_named = false;
        for (position, argument) in arguments.into_iter().enumerate() {
            let (index, argument) = match argument {
                Argument::Named(name, argument) => {
                    has_named = true;
                    let index = parameters
                        .iter()
                        .position(|parameter| parameter.declaration.name == name)
                        .ok_or_else(|| {
                            self.fail(448, format!("Named argument not found: {name}"))
                        })?;
                    (index, *argument)
                }
                _ if has_named => {
                    return Err(self.fail(450, "Positional argument after named argument"));
                }
                _ => (position, argument),
            };
            let slot = bound
                .get_mut(index)
                .ok_or_else(|| self.fail(450, "Wrong number of arguments"))?;
            if slot.replace(argument).is_some() {
                return Err(self.fail(
                    448,
                    format!(
                        "Argument specified twice: {}",
                        parameters[index].declaration.name
                    ),
                ));
            }
        }
        Ok(bound
            .into_iter()
            .map(|argument| argument.unwrap_or(Argument::Unmapped))
            .collect())
    }

    fn read_argument(&mut self, argument: Argument) -> Result<Value, RuntimeError> {
        match argument {
            Argument::Value(value) | Argument::Element { value, .. } => Ok(value),
            Argument::Variable(binding) => self.read_slot(&binding.slot),
            Argument::Field(slot, _receiver) => self.read_slot(&slot),
            Argument::Omitted | Argument::Unmapped => Ok(Value::Missing),
            Argument::Named(name, _) => {
                Err(self.fail(448, format!("Named argument not found: {name}")))
            }
        }
    }

    fn instantiate_automatic(
        &mut self,
        class: &str,
        owner: *const RefCell<Variable>,
        indexes: Vec<i32>,
    ) -> Result<Value, RuntimeError> {
        let key = (owner, indexes);
        if !self.auto_initializing.insert(key.clone()) {
            return Err(self.fail(28, "Object variable is already initializing"));
        }
        let previous_session = self.active;
        if self.sessions[0]
            .default_instances
            .get(class)
            .is_some_and(|instance| Rc::as_ptr(&instance.slot) == owner)
        {
            self.active = 0;
        }
        let value = self.new_instance(class);
        self.active = previous_session;
        self.auto_initializing.remove(&key);
        value
    }

    fn read_slot(&mut self, slot: &Rc<RefCell<Variable>>) -> Result<Value, RuntimeError> {
        let variable = slot.borrow();
        let value = variable.read();
        let Type::Class(class) = &variable.kind else {
            return Ok(value);
        };
        if !variable.auto_new || value != Value::Nothing {
            return Ok(value);
        }
        let class = class.clone();
        let (owner, indexes) = variable.element.as_ref().map_or_else(
            || (Rc::as_ptr(slot), Vec::new()),
            |element| (Rc::as_ptr(&element.owner), element.indexes.clone()),
        );
        drop(variable);
        let created = self.instantiate_automatic(&class, owner, indexes)?;
        slot.borrow_mut()
            .write(created.clone())
            .map_err(|fault| self.fault(fault))?;
        Ok(created)
    }

    fn read_array_index(
        &mut self,
        owner: &Rc<RefCell<Variable>>,
        indexes: &[i32],
    ) -> Result<Value, RuntimeError> {
        let slot = owner.borrow();
        if let Some(entry) = self.param_entry(&slot, indexes)? {
            drop(slot);
            return self.read_slot(&entry);
        }
        let Some(array) = slot.array_contents() else {
            return Err(self.fail(13, "Expected an array"));
        };
        let value = array.get(indexes).map_err(|fault| self.fault(fault))?;
        let Type::Class(class) = &array.element else {
            return Ok(value);
        };
        if !slot.auto_new || value != Value::Nothing {
            return Ok(value);
        }
        let class = class.clone();
        drop(array);
        drop(slot);
        let iteration = ArrayIteration::begin(Rc::clone(owner));
        let created = self.instantiate_automatic(&class, Rc::as_ptr(owner), indexes.to_vec())?;
        drop(iteration);
        let mut slot = owner.borrow_mut();
        let Value::Array(array) = &mut slot.value else {
            return Err(self.fail(13, "Expected an array"));
        };
        array
            .insert(indexes.to_vec(), created.clone())
            .map_err(|fault| self.fault(fault))?;
        Ok(created)
    }

    fn arguments(
        &mut self,
        scope: &mut Slots,
        expressions: &[Expression],
    ) -> Result<Vec<Argument>, RuntimeError> {
        expressions
            .iter()
            .map(|expr| self.argument(scope, expr))
            .collect()
    }

    fn argument(&mut self, scope: &mut Slots, expr: &Expression) -> Result<Argument, RuntimeError> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        match expr {
            Expression::Call(name, expressions)
                if !expressions.is_empty()
                    && let Some(slot) = self.array_slot(scope, name)? =>
            {
                self.array_element_argument(scope, slot, expressions, None)
            }
            Expression::Omitted => Ok(Argument::Omitted),
            Expression::NamedArgument(name, value) => {
                let value = self.argument(scope, value)?;
                Ok(Argument::Named(name.clone(), Box::new(value)))
            }
            Expression::Name(name) if let Some(binding) = self.variable_binding(scope, name)? => {
                Ok(Argument::Variable(binding))
            }
            Expression::WithObject if let Some(binding) = self.with_objects.last().and_then(|with| with.record.clone()) => {
                Ok(Argument::Variable(binding))
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if arguments.is_empty()
                && let Some(module) = self.project_module_index(scope, object, name)
                && let Some(slot) = self.project_field(module, name) =>
            {
                Ok(Argument::Variable(slot.into()))
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if !arguments.is_empty()
                && let Some(module) = self.project_module_index(scope, object, name)
                && let Some(slot) = self.project_field(module, name)
                && matches!(slot.borrow().value, Value::Array(_)) =>
            {
                self.array_element_argument(scope, slot, arguments, None)
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if self.project_module_index(scope, object, name).is_none()
                && !matches!(object.as_ref(), Expression::Name(receiver)
                        if (matches!(receiver.as_str(), "err" | "vba")
                            || self.current_module().enums.contains_key(receiver)
                            || self.project_enum(receiver)?.is_some())
                            && self.variable(scope, receiver)?.is_none()) =>
            {
                self.tick()?;
                self.object_member_argument(scope, object, name, arguments)
            }
            _ => self.evaluate(scope, expr).map(Argument::Value),
        }
    }

    fn array_element_argument(
        &mut self,
        scope: &mut Slots,
        owner: Rc<RefCell<Variable>>,
        expressions: &[Expression],
        receiver: Option<ClassObject>,
    ) -> Result<Argument, RuntimeError> {
        let indexes = self.array_indexes(scope, expressions)?;
        let slot = owner.borrow();
        if let Some(entry) = self.param_entry(&slot, &indexes)? {
            return Ok(Argument::Variable(entry.into()));
        }
        let Some(array) = slot.array_contents() else {
            return Err(self.fail(13, "Expected an array"));
        };
        let read_only = slot.read_only;
        let kind = array.element.clone();
        drop(array);
        drop(slot);
        let value = self.read_array_index(&owner, &indexes)?;
        if read_only {
            return Ok(Argument::Value(value));
        }
        Ok(Argument::Element {
            owner,
            receiver,
            indexes,
            kind,
            value,
        })
    }

    fn bind_reference_argument(
        &self,
        argument: Argument,
        field_receivers: &mut Vec<ClassObject>,
    ) -> Result<Argument, RuntimeError> {
        if let Argument::Field(slot, receiver) = argument {
            // The instance stays alive as long as the callee can use its field.
            field_receivers.push(receiver);
            Ok(Argument::Variable(slot.into()))
        } else {
            self.bind_array_element(argument, field_receivers)
        }
    }

    fn bind_array_element(
        &self,
        argument: Argument,
        field_receivers: &mut Vec<ClassObject>,
    ) -> Result<Argument, RuntimeError> {
        let Argument::Element {
            owner,
            receiver,
            indexes,
            kind,
            ..
        } = argument
        else {
            return Ok(argument);
        };
        let mut slot = owner.borrow_mut();
        let Some(array) = slot.array_contents() else {
            return Err(self.fail(13, "Expected an array"));
        };
        if array.element != kind {
            return Err(self.fail(13, "Array element type changed while evaluating arguments"));
        }
        array.get(&indexes).map_err(|fault| self.fault(fault))?;
        drop(array);
        let alias = new_slot(kind, Value::Empty);
        slot.array_locks += 1;
        alias.borrow_mut().auto_new = slot.auto_new;
        drop(slot);
        alias.borrow_mut().element = Some(ArrayElement { owner, indexes });
        field_receivers.extend(receiver);
        Ok(Argument::Variable(alias.into()))
    }

    fn intrinsic(
        &mut self,
        name: &str,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        match intrinsic {
            Intrinsic::Rgb => return self.rgb(arguments),
            Intrinsic::Annuity(function) => return self.annuity(function, arguments),
            Intrinsic::PaymentPortion { principal } => {
                return self.payment_portion(principal, arguments);
            }
            Intrinsic::Depreciation { sum_of_years } => {
                return self.depreciation(sum_of_years, arguments);
            }
            Intrinsic::DecliningBalance => return self.declining_balance(arguments),
            Intrinsic::NetPresentValue => return self.net_present_value(arguments),
            Intrinsic::ModifiedInternalRate => return self.modified_internal_rate(arguments),
            Intrinsic::InternalRate => return self.internal_rate(arguments),
            Intrinsic::AnnuityRate => return self.annuity_rate(arguments),
            Intrinsic::Rnd => {
                let [number] = self.bind_intrinsic_arguments(arguments, &["number"])?;
                let number = match number {
                    Some(number) => {
                        let number = self.scalar(number)?;
                        let Value::Single(number) = self.coerce(number, &Type::Single)? else {
                            unreachable!()
                        };
                        number
                    }
                    None => 1.,
                };
                return Ok(self.random_value(number));
            }
            Intrinsic::QbColor => return self.qb_color(arguments),
            Intrinsic::FreeFile => return self.free_file(arguments),
            Intrinsic::FileAttr => return self.file_attr(arguments),
            Intrinsic::Dir => return self.find_file(arguments),
            Intrinsic::FileCopy => return self.file_copy(arguments),
            Intrinsic::ProgramSettings(operation) => return self.program_settings(operation, arguments),
            Intrinsic::Input { bytes } => return self.input_characters(arguments, bytes),
            Intrinsic::InputBox => return self.input_box(arguments),
            Intrinsic::MsgBox => return self.message_box(arguments),
            Intrinsic::Round => return self.round_number(arguments),
            Intrinsic::Partition => return self.partition(arguments),
            Intrinsic::CallByName => return self.call_by_name(arguments),
            Intrinsic::CreateObject => {
                let [Some(class), server] =
                    self.bind_intrinsic_arguments(arguments, &["class", "servername"])?
                else {
                    return Err(self.fail(449, "CreateObject requires Class"));
                };
                let mut arguments = vec![self.scalar(class)?];
                if let Some(server) = server {
                    arguments.push(self.scalar(server)?);
                }
                return self.create_automation_object(&arguments);
            }
            Intrinsic::GetObject => {
                let [path, class] = self.bind_intrinsic_arguments(arguments, &["pathname", "class"])?;
                if path.is_none() && class.is_none() {
                    return Err(self.fail(449, "GetObject requires PathName or Class"));
                }
                let path = path.map(|value| self.scalar(value)).transpose()?.unwrap_or(Value::Missing);
                let class = class.map(|value| self.scalar(value)).transpose()?.unwrap_or(Value::Missing);
                if matches!(&path, Value::Text(path) if path.is_empty())
                    && matches!(&class, Value::Text(class) if class.eq_ignore_ascii_case("Scripting.Dictionary")
                        || class.eq_ignore_ascii_case("VBScript.RegExp") || class.eq_ignore_ascii_case("VBScript.RegExp.55"))
                {
                    return self.create_automation_object(&[class]);
                }
                return self.host.global("getobject", &[path, class]).map_err(|error| self.host_error(error))?
                    .ok_or_else(|| self.fail(429, "The host cannot retrieve this Automation object"));
            }
            Intrinsic::Command => {
                if !arguments.is_empty() {
                    return Err(self.fail(450, "Command takes no arguments"));
                }
                let text = self.host.command_arguments().ok_or_else(|| {
                    self.fail(35, "The VBA host does not expose startup arguments")
                })?;
                if text.len() > MAX_TEXT_BYTES {
                    return Err(self.fail(14, "VBA string exceeds the execution limit"));
                }
                return Ok(Value::Text(text.to_owned()));
            }
            Intrinsic::Environ => return self.environment_value(arguments),
            Intrinsic::StrConv => return self.string_conversion(arguments),
            Intrinsic::RepeatCharacter => return self.repeat_character(name, arguments),
            Intrinsic::ErrorText => return self.error_text(arguments),
            Intrinsic::ErrorLine => {
                return if arguments.is_empty() {
                    Ok(self.error_line())
                } else {
                    Err(self.fail(450, "Erl takes no arguments"))
                };
            }
            Intrinsic::Clock(function) => {
                if !arguments.is_empty() {
                    return Err(self.fail(450, "Date and time functions take no arguments"));
                }
                return self.clock_value(function);
            }
            _ => {}
        }
        if matches!(intrinsic, Intrinsic::DateSerial | Intrinsic::TimeSerial) {
            return self.date_serial(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::DateAdd) {
            return self.date_add(arguments);
        }
        if matches!(intrinsic, Intrinsic::DateDiff | Intrinsic::CalendarPart) {
            return self.calendar_interval(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::WeekdayName | Intrinsic::MonthName) {
            return self.calendar_name(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::Weekday) {
            return self.weekday(arguments);
        }
        if let Intrinsic::Format { string_result } = intrinsic {
            return self.format_named(string_result, arguments);
        }
        if matches!(intrinsic, Intrinsic::FormatDateTime) {
            return self.format_datetime(arguments);
        }
        if matches!(
            intrinsic,
            Intrinsic::FormatCurrency | Intrinsic::FormatNumber | Intrinsic::FormatPercent
        ) {
            return self.format_number(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::IIf) {
            return self.iif(arguments);
        }
        if matches!(intrinsic, Intrinsic::Choose | Intrinsic::Switch) {
            return self.select_value(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::Split | Intrinsic::Join) {
            return self.string_array(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::Filter) {
            return self.filter_strings(arguments);
        }
        if matches!(
            intrinsic,
            Intrinsic::InStr | Intrinsic::InStrB | Intrinsic::InStrRev
        ) {
            return self.string_search(intrinsic, arguments);
        }
        if matches!(intrinsic, Intrinsic::Replace) {
            return self.string_replace(arguments);
        }
        if matches!(intrinsic, Intrinsic::StrComp) {
            return self.string_comparison(arguments);
        }
        if matches!(intrinsic, Intrinsic::Array) {
            let values = arguments
                .into_iter()
                .map(|argument| self.read_argument(argument))
                .collect::<Result<Vec<_>, _>>()?;
            let base = if name == "vba.array" {
                0
            } else {
                self.current_module().array_base
            };
            return Ok(Value::Array(Box::new(crate::VbaArray::from_values(
                base, values,
            ))));
        }
        if let Intrinsic::Bound { upper } = intrinsic {
            let [array, dimension] =
                self.bind_intrinsic_arguments(arguments, &["arrayname", "dimension"])?;
            let array = array.ok_or_else(|| self.fail(449, "Array argument is required"))?;
            let Value::Array(array) = array else {
                return Err(self.fail(13, "Expected an array"));
            };
            let dimension = dimension
                .map(|value| self.array_index(value))
                .transpose()?
                .unwrap_or(1);
            return array
                .bound(dimension, upper)
                .map(Value::Long)
                .map_err(|fault| self.fault(fault));
        }
        if matches!(
            intrinsic,
            Intrinsic::Left | Intrinsic::Right | Intrinsic::Mid
        ) {
            return self.substring(name, intrinsic, arguments);
        }
        let Ok([argument]) = <[Argument; 1]>::try_from(arguments) else {
            return Err(self.fail(450, format!("Wrong argument count for {name}")));
        };
        let argument = match argument {
            Argument::Named(parameter, value) => {
                if intrinsic.unary_parameter() != Some(parameter.as_str()) {
                    return Err(self.fail(448, format!("Named argument not found: {parameter}")));
                }
                *value
            }
            argument => argument,
        };
        if matches!(intrinsic, Intrinsic::Len | Intrinsic::LenB) {
            return self.string_length(argument, matches!(intrinsic, Intrinsic::LenB));
        }
        if matches!(intrinsic, Intrinsic::VarType) && matches!(argument.declared_type(), Some(Type::Record(_))) {
            return Ok(Value::Integer(0));
        }
        let value = self.read_argument(argument)?;
        match intrinsic {
            Intrinsic::IsEmpty => Ok(Value::Boolean(value == Value::Empty)),
            Intrinsic::IsNull => Ok(Value::Boolean(value == Value::Null)),
            Intrinsic::IsMissing => Ok(Value::Boolean(value == Value::Missing)),
            Intrinsic::IsObject => Ok(Value::Boolean(value.is_object())),
            Intrinsic::IsError => Ok(Value::Boolean(matches!(
                self.scalar(value)?,
                Value::Error(_) | Value::Missing
            ))),
            Intrinsic::CVErr => {
                let value = self.scalar(value)?;
                if matches!(value, Value::Error(_)) {
                    return Ok(value);
                }
                let Value::Long(code) = self.coerce(value, &Type::Long)? else {
                    unreachable!();
                };
                u16::try_from(code)
                    .map(Value::Error)
                    .map_err(|_| self.fail(5, "Invalid error number"))
            }

            Intrinsic::IsArray => Ok(Value::Boolean(matches!(value, Value::Array(_)))),
            Intrinsic::TypeName => {
                let name = match &value {
                    Value::Object(handle) => self.host.object_type_name(*handle).unwrap_or("Unknown").to_owned(),
                    _ => stored_type_name(&value).expect("non-host type"),
                };
                Ok(Value::Text(name))
            }
            Intrinsic::VarType => {
                let value = match value {
                    Value::Instance(instance) => {
                        let module = Rc::clone(&instance.0.module.code);
                        if let Some(getter) = module.default_getter().filter(|getter| {
                            getter
                                .parameters
                                .iter()
                                .all(|parameter| parameter.default.is_some())
                        }) {
                            self.call_on_instance(instance, getter, Vec::new())?
                        } else {
                            Value::Instance(instance)
                        }
                    }
                    Value::Object(object) => self
                        .host
                        .member(object, "value", &[])
                        .map_err(|error| self.host_error(error))?
                        .unwrap_or(value),
                    value => value,
                };
                Ok(Value::Integer(value.type_code()))
            }
            Intrinsic::IsDate => {
                let value = self.scalar(value)?;
                Ok(Value::Boolean(match value {
                    Value::Date(serial) => crate::date::validate(serial).is_ok(),
                    Value::Text(text) => crate::date::parse_localized_with_date(
                        &text,
                        &self.regional,
                        || self.local_date(),
                    )
                    .is_ok(),
                    _ => false,
                }))
            }
            Intrinsic::IsNumeric => {
                let value = self.scalar(value)?;
                Ok(Value::Boolean(match &value {
                    Value::Date(_) | Value::Empty => false,
                    Value::Boolean(_) => true,
                    Value::Text(_) => self
                        .coerce(value.clone(), &Type::Double)
                        .is_ok_and(|value| value.worksheet_number().is_some()),
                    _ => value.worksheet_number().is_some(),
                }))
            }
            Intrinsic::DatePart(part) => {
                let value = self.scalar(value)?;
                if value == Value::Null {
                    return Ok(Value::Null);
                }
                let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
                    unreachable!();
                };
                crate::date::calendar_component(serial, part, self.regional.hijri)
                    .map(Value::Integer)
                    .map_err(|fault| self.fault(fault))
            }
            Intrinsic::DateValue | Intrinsic::TimeValue => {
                let value = self.scalar(value)?;
                let time_only = matches!(intrinsic, Intrinsic::TimeValue);
                if value == Value::Null && time_only {
                    return Ok(Value::Null);
                }
                let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
                    unreachable!();
                };
                Ok(Value::Date(if time_only {
                    serial.fract().abs()
                } else {
                    serial.trunc()
                }))
            }
            Intrinsic::CDec => {
                let value = self.scalar(value)?;
                self.regional_input(value, &Type::Double)?
                    .decimal()
                    .map_err(|fault| self.fault(fault))
            }
            Intrinsic::Convert(target) => {
                let value = self.scalar(value)?;
                self.regional_input(value, &target)?
                    .convert_explicitly(&target)
                    .map_err(|f| self.fault(f))
            }
            Intrinsic::MacId => {
                let signature = self.string_argument(value)?;
                let (bytes, _, unmappable) = encoding_rs::MACINTOSH.encode(&signature);
                match (unmappable, <[u8; 4]>::try_from(bytes.as_ref())) {
                    (false, Ok(code)) => Ok(Value::Long(i32::from_be_bytes(code))),
                    _ => Err(self.fail(5, "MacID requires a four-character Macintosh code")),
                }
            }
            Intrinsic::RadixString { octal } => {
                let value = self.scalar(value)?;
                if value == Value::Null {
                    return self.null_string_result(name);
                }
                let number = match value {
                    Value::LongLong(number) => number,
                    value => {
                        let Value::Long(number) = self.coerce(value, &Type::Long)? else {
                            unreachable!()
                        };
                        i64::from(number)
                    }
                };
                let bits = match number {
                    -32_767..=-1 => u64::from(number as u16),
                    -2_147_483_648..=-32_768 => u64::from(number as u32),
                    _ => number as u64,
                };
                Ok(Value::Text(if octal {
                    format!("{bits:o}")
                } else {
                    format!("{bits:X}")
                }))
            }
            Intrinsic::Str => {
                let value = self.scalar(value)?;
                match value {
                    Value::Null => self.null_string_result(name),
                    Value::Error(_) => Ok(Value::Text(value.text())),
                    Value::Date(_) => self.coerce(value, &Type::String),
                    value => {
                        let numeric = match value {
                            Value::Byte(_)
                            | Value::Integer(_)
                            | Value::Long(_)
                            | Value::LongLong(_)
                            | Value::Single(_)
                            | Value::Double(_)
                            | Value::Currency(_)
                            | Value::Decimal(_) => value,
                            _ => self.coerce(value, &Type::Double)?,
                        };
                        let number = numeric.number().map_err(|fault| self.fault(fault))?;
                        let Value::Text(mut text) = numeric
                            .convert(&Type::String)
                            .map_err(|fault| self.fault(fault))?
                        else {
                            unreachable!("Numeric conversion produces a text string");
                        };
                        if number >= 0. {
                            text.insert(0, ' ');
                        }
                        Ok(Value::Text(text))
                    }
                }
            }
            Intrinsic::Val => {
                let value = self.scalar(value)?;
                let text = self.coerce(value, &Type::String)?;
                crate::value::val(&text.text()).map_err(|fault| self.fault(fault))
            }
            Intrinsic::LTrim | Intrinsic::RTrim | Intrinsic::Trim => {
                let value = self.scalar(value)?;
                if value == Value::Null {
                    return self.null_string_result(name);
                }
                let value = self.coerce(value, &Type::String)?;
                if let Value::Text(text) = value {
                    let trimmed = match intrinsic {
                        Intrinsic::LTrim => text.trim_start_matches(' '),
                        Intrinsic::RTrim => text.trim_end_matches(' '),
                        _ => text.trim_matches(' '),
                    };
                    return Ok(Value::Text(trimmed.into()));
                }
                let bytes = value.string_bytes();
                let (units, tail) = bytes.as_chunks::<2>();
                let space = [b' ', 0];
                let start = if matches!(intrinsic, Intrinsic::RTrim) {
                    0
                } else {
                    units.iter().take_while(|&&unit| unit == space).count()
                };
                let end = if matches!(intrinsic, Intrinsic::LTrim) || !tail.is_empty() {
                    units.len()
                } else {
                    units[start..]
                        .iter()
                        .rposition(|&unit| unit != space)
                        .map_or(start, |last| start + last + 1)
                };
                let mut trimmed = bytes[start * 2..end * 2].to_vec();
                trimmed.extend_from_slice(tail);
                Ok(Value::from_string_bytes(trimmed))
            }
            Intrinsic::StrReverse => {
                let value = self.scalar(value)?;
                let value = self.coerce(value, &Type::String)?;
                let mut units = value.utf16().into_owned();
                units.reverse();
                Ok(Value::from_utf16(units))
            }
            Intrinsic::LowerCase | Intrinsic::UpperCase => {
                let value = self.scalar(value)?;
                if value == Value::Null {
                    return self.null_string_result(name);
                }
                let value = self.coerce(value, &Type::String)?;
                let conversion = if matches!(intrinsic, Intrinsic::UpperCase) {
                    1
                } else {
                    2
                };
                crate::string_conversion::convert_text(&value, conversion, None)
                    .map_err(|fault| self.fault(fault))
            }
            Intrinsic::Abs | Intrinsic::Sgn | Intrinsic::Int | Intrinsic::Fix => {
                let value = self.scalar(value)?;
                let value = self.regional_input(value, &Type::Double)?;
                match intrinsic {
                    Intrinsic::Abs => value.absolute(),
                    Intrinsic::Sgn => value.sign(),
                    _ => value.integral_part(matches!(intrinsic, Intrinsic::Int)),
                }
                .map_err(|fault| self.fault(fault))
            }
            Intrinsic::FileLen => {
                let path = self.string_argument(value)?;
                let length = if self.sessions[0].output_files.values().any(|file| file.path == path) {
                    0
                } else if let Some(file) = self.sessions[0]
                    .input_files
                    .values()
                    .find(|file| file.path == path)
                {
                    file.input.length
                } else {
                    self.host
                        .open_sequential_input(&path)
                        .map_err(|error| self.host_error(error))?
                        .length
                };
                i32::try_from(length)
                    .map(Value::Long)
                    .map_err(|_| self.fault(crate::value::OVERFLOW))
            }
            Intrinsic::GetAttr => {
                let path = self.string_argument(value)?;
                self.host.file_attributes(&path).map(Value::Integer).map_err(|error| self.host_error(error))
            }
            Intrinsic::FileDateTime => {
                let path = self.string_argument(value)?;
                let timestamp = self
                    .host
                    .file_modified_time(&path)
                    .map_err(|error| self.host_error(error))?;
                crate::date::from_system_time(timestamp)
                    .map(Value::Date)
                    .map_err(|fault| self.fault(fault))
            }
            Intrinsic::Eof | Intrinsic::Lof | Intrinsic::Loc | Intrinsic::Seek => {
                let number = self.file_number(value)?;
                let mode = self.file_mode(number)?;
                if let Some(file) = self.sessions[0].output_files.get(&number) {
                    return match intrinsic {
                        Intrinsic::Lof => Ok(Value::Long(file.count as i32)),
                        Intrinsic::Loc => Ok(Value::Long(mode.loc(u64::from(file.position)) as i32)),
                        Intrinsic::Seek => Ok(Value::Long(mode.seek(u64::from(file.position)) as i32)),
                        Intrinsic::Eof if file.readable => Ok(Value::Boolean(file.position >= file.count)),
                        _ => Err(self.fail(54, "File is open for output")),
                    };
                }
                let input = self.input_file(number)?;
                let value = match intrinsic {
                    Intrinsic::Eof => {
                        return input
                            .reader
                            .fill_buf()
                            .map(|buffer| Value::Boolean(buffer.is_empty()))
                            .map_err(|_| self.fail(57, "Device I/O error"));
                    }
                    Intrinsic::Lof => input
                        .reader
                        .stream_position()
                        .and_then(|offset| {
                            let length = input.reader.seek(SeekFrom::End(0));
                            let restored = input.reader.seek(SeekFrom::Start(offset));
                            length.and_then(|length| restored.map(|_| length))
                        })
                        .map_err(|_| self.fail(57, "Device I/O error"))?,
                    _ => {
                        let offset = input
                            .reader
                            .stream_position()
                            .map_err(|_| self.fail(57, "Device I/O error"))?;
                        if matches!(intrinsic, Intrinsic::Loc) {
                            mode.loc(offset)
                        } else {
                            mode.seek(offset)
                        }
                    }
                };
                i32::try_from(value)
                    .map(Value::Long)
                    .map_err(|_| self.fault(crate::value::OVERFLOW))
            }
            Intrinsic::AscB => {
                let value = self.scalar(value)?;
                let value = self.coerce(value, &Type::String)?;
                let byte = value
                    .string_bytes()
                    .first()
                    .copied()
                    .ok_or_else(|| self.fail(5, "AscB requires a non-empty string"))?;
                Ok(Value::Integer(i16::from(byte)))
            }
            Intrinsic::ChrB => {
                let value = self.scalar(value)?;
                let Value::Long(number) = self.coerce(value, &Type::Long)? else {
                    unreachable!()
                };
                let byte = u8::try_from(number)
                    .map_err(|_| self.fail(5, "ChrB code is outside the byte range"))?;
                Ok(Value::from_string_bytes(vec![byte]))
            }
            Intrinsic::AscW => {
                let value = self.scalar(value)?;
                let value = self.coerce(value, &Type::String)?;
                let unit = value
                    .utf16()
                    .first()
                    .copied()
                    .ok_or_else(|| self.fail(5, "AscW requires a non-empty string"))?;
                Ok(Value::Integer(unit as i16))
            }
            Intrinsic::ChrW => {
                let value = self.scalar(value)?;
                let Value::Long(number) = value.convert(&Type::Long).map_err(|f| self.fault(f))?
                else {
                    unreachable!()
                };
                if !(-32_768..=65_535).contains(&number) {
                    return Err(self.fail(5, "ChrW code is outside the 16-bit range"));
                }
                Ok(Value::from_utf16(vec![number as u16]))
            }
            Intrinsic::Asc => {
                let value = self.scalar(value)?;
                let value = self.coerce(value, &Type::String)?;
                let units = value.utf16();
                let first = char::decode_utf16(units.iter().take(2).copied())
                    .next()
                    .ok_or_else(|| self.fail(5, "Asc requires a non-empty string"))?
                    .unwrap_or('?');
                let mut buffer = [0u8; 4];
                let (bytes, _, replaced) =
                    self.ansi_encoding()?.encode(first.encode_utf8(&mut buffer));
                let code = match (replaced, bytes.as_ref()) {
                    (true, _) => i16::from(b'?'),
                    (false, [byte]) => i16::from(*byte),
                    (false, [high, low]) => i16::from_be_bytes([*high, *low]),
                    _ => return Err(self.fail(5, "Asc requires a one- or two-byte character code")),
                };
                Ok(Value::Integer(code))
            }
            Intrinsic::Chr => {
                let value = self.scalar(value)?;
                let Value::Long(number) = self.coerce(value, &Type::Long)? else {
                    unreachable!()
                };
                let encoding = self.ansi_encoding()?;
                if !(0..=255).contains(&number)
                    && (encoding.is_single_byte() || !(-32768..=65535).contains(&number))
                {
                    return Err(self.fail(5, "Chr code is outside the character set"));
                }
                let bytes = (number as u16).to_be_bytes();
                let bytes = if !(0..=255).contains(&number) {
                    &bytes[..]
                } else {
                    &bytes[1..]
                };
                let (text, invalid) = encoding.decode_without_bom_handling(bytes);
                if invalid || text.chars().count() != 1 {
                    return Err(self.fail(5, "Chr code does not represent one character"));
                }
                Ok(Value::Text(text.into_owned()))
            }
            Intrinsic::Space => {
                let count = self.substring_quantity(value)?;
                if count > MAX_TEXT_BYTES {
                    return Err(self.fail(14, "VBA string exceeds the execution limit"));
                }
                Ok(Value::Text(" ".repeat(count)))
            }
            Intrinsic::Math(function) => self.math(function, value),
            Intrinsic::DateSerial
            | Intrinsic::TimeSerial
            | Intrinsic::Rgb
            | Intrinsic::Rnd
            | Intrinsic::Round
            | Intrinsic::Annuity(_)
            | Intrinsic::PaymentPortion { .. }
            | Intrinsic::Depreciation { .. }
            | Intrinsic::DecliningBalance
            | Intrinsic::NetPresentValue
            | Intrinsic::ModifiedInternalRate
            | Intrinsic::InternalRate
            | Intrinsic::AnnuityRate
            | Intrinsic::QbColor
            | Intrinsic::Partition
            | Intrinsic::CallByName
            | Intrinsic::CreateObject
            | Intrinsic::GetObject
            | Intrinsic::FileCopy
            | Intrinsic::ProgramSettings(_)
            | Intrinsic::Command
            | Intrinsic::Environ
            | Intrinsic::RepeatCharacter
            | Intrinsic::ErrorText
            | Intrinsic::ErrorLine
            | Intrinsic::FreeFile
            | Intrinsic::FileAttr
            | Intrinsic::Dir
            | Intrinsic::Input { .. }
            | Intrinsic::InputBox
            | Intrinsic::MsgBox
            | Intrinsic::Clock(_)
            | Intrinsic::DateAdd
            | Intrinsic::DateDiff
            | Intrinsic::CalendarPart
            | Intrinsic::Weekday
            | Intrinsic::WeekdayName
            | Intrinsic::MonthName
            | Intrinsic::Format { .. }
            | Intrinsic::FormatDateTime
            | Intrinsic::FormatCurrency
            | Intrinsic::FormatNumber
            | Intrinsic::FormatPercent
            | Intrinsic::IIf
            | Intrinsic::Choose
            | Intrinsic::Switch
            | Intrinsic::Array
            | Intrinsic::Split
            | Intrinsic::Join
            | Intrinsic::Filter
            | Intrinsic::InStr
            | Intrinsic::InStrB
            | Intrinsic::InStrRev
            | Intrinsic::Replace
            | Intrinsic::StrComp
            | Intrinsic::StrConv
            | Intrinsic::Bound { .. }
            | Intrinsic::Left
            | Intrinsic::Right
            | Intrinsic::Mid
            | Intrinsic::Len
            | Intrinsic::LenB => {
                unreachable!()
            }
        }
    }

    fn annuity(
        &mut self,
        function: crate::financial::Annuity,
        mut arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        Self::normalize_payment_due(&mut arguments);
        let [Some(rate), Some(second), Some(third), fourth, due] =
            self.bind_intrinsic_arguments(arguments, &function.parameters())?
        else {
            return Err(self.fail(449, "Three annuity arguments are required"));
        };
        let rate = self.financial_number(rate)?;
        let second = self.financial_number(second)?;
        let third = self.financial_number(third)?;
        let fourth = self.financial_number(fourth.unwrap_or(Value::Empty))?;
        let due = self.financial_due(due)?;
        function
            .evaluate(rate, second, third, fourth, due)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn payment_portion(
        &mut self,
        principal: bool,
        mut arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        Self::normalize_payment_due(&mut arguments);
        let [
            Some(rate),
            Some(period),
            Some(periods),
            Some(present),
            future,
            due,
        ] =
            self.bind_intrinsic_arguments(arguments, &["rate", "per", "nper", "pv", "fv", "due"])?
        else {
            return Err(self.fail(
                449,
                "Payment requires the rate, payment period, number of periods, and present value",
            ));
        };
        let rate = self.financial_number(rate)?;
        let period = self.financial_number(period)?;
        let periods = self.financial_number(periods)?;
        let present = self.financial_number(present)?;
        let future = self.financial_number(future.unwrap_or(Value::Empty))?;
        let due = self.financial_due(due)?;
        crate::financial::payment_portion(principal, rate, period, periods, present, future, due)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn normalize_payment_due(arguments: &mut [Argument]) {
        for argument in arguments {
            // The VBA reference calls the parameter Type; MS-VBAL calls it Due.
            if let Argument::Named(name, _) = argument
                && name == "type"
            {
                *name = "due".into();
            }
        }
    }

    fn financial_due(&mut self, due: Option<Value>) -> Result<i16, RuntimeError> {
        let due = self.scalar(due.unwrap_or(Value::Empty))?;
        let Value::Integer(due) = self.coerce(due, &Type::Integer)? else {
            unreachable!();
        };
        // Excel VBA treats every nonzero payment-timing flag as beginning-of-period.
        Ok(i16::from(due != 0))
    }

    fn financial_number(&mut self, value: Value) -> Result<f64, RuntimeError> {
        let value = self.scalar(value)?;
        let Value::Double(value) = self.coerce(value, &Type::Double)? else {
            unreachable!();
        };
        Ok(value)
    }

    fn depreciation(
        &mut self,
        sum_of_years: bool,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let [cost, salvage, life, period] = if sum_of_years {
            let [cost, salvage, life, Some(period)] =
                self.bind_intrinsic_arguments(arguments, &["cost", "salvage", "life", "period"])?
            else {
                return Err(self.fail(449, "A period is required for SYD"));
            };
            [cost, salvage, life, Some(period)]
        } else {
            let [cost, salvage, life] =
                self.bind_intrinsic_arguments(arguments, &["cost", "salvage", "life"])?;
            [cost, salvage, life, None]
        };
        let (Some(cost), Some(salvage), Some(life)) = (cost, salvage, life) else {
            return Err(self.fail(
                449,
                "Asset cost, salvage value, and useful life are required",
            ));
        };
        let cost = self.financial_number(cost)?;
        let salvage = self.financial_number(salvage)?;
        let life = self.financial_number(life)?;
        let period = period
            .map(|value| self.financial_number(value))
            .transpose()?;
        crate::financial::depreciation(cost, salvage, life, period)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn declining_balance(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(cost), Some(salvage), Some(life), Some(period), factor] = self
            .bind_intrinsic_arguments(
                arguments,
                &["cost", "salvage", "life", "period", "factor"],
            )?
        else {
            return Err(self.fail(
                449,
                "DDB requires asset cost, salvage value, useful life, and period",
            ));
        };
        let cost = self.financial_number(cost)?;
        let salvage = self.financial_number(salvage)?;
        let life = self.financial_number(life)?;
        let period = self.financial_number(period)?;
        let factor = self.financial_number(factor.unwrap_or(Value::Double(2.0)))?;
        crate::financial::declining_balance(cost, salvage, life, period, factor)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn net_present_value(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(rate), Some(values)] =
            self.bind_intrinsic_arguments(arguments, &["rate", "values"])?
        else {
            return Err(self.fail(449, "NPV requires a rate and cash flow values"));
        };
        let rate = self.financial_number(rate)?;
        crate::financial::net_present_value(rate, self.cash_flows(values)?)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn modified_internal_rate(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(values), Some(finance_rate), Some(reinvest_rate)] =
            self.bind_intrinsic_arguments(arguments, &["values", "finance_rate", "reinvest_rate"])?
        else {
            return Err(self.fail(
                449,
                "MIRR requires cash flow values, a finance rate and a reinvestment rate",
            ));
        };
        let finance_rate = self.financial_number(finance_rate)?;
        let reinvest_rate = self.financial_number(reinvest_rate)?;
        crate::financial::modified_internal_rate(
            finance_rate,
            reinvest_rate,
            self.cash_flows(values)?,
        )
        .map(Value::Double)
        .map_err(|fault| self.fault(fault))
    }

    fn internal_rate(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(values), guess] =
            self.bind_intrinsic_arguments(arguments, &["values", "guess"])?
        else {
            return Err(self.fail(449, "IRR requires cash flow values"));
        };
        let guess = self.financial_number(guess.unwrap_or(Value::Double(0.1)))?;
        let mut values: Vec<_> = self.cash_flows(values)?.collect();
        crate::financial::internal_rate(&mut values, guess, &mut self.remaining)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn annuity_rate(&mut self, mut arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        Self::normalize_payment_due(&mut arguments);
        let [
            Some(periods),
            Some(payment),
            Some(present),
            future,
            due,
            guess,
        ] =
            self.bind_intrinsic_arguments(arguments, &["nper", "pmt", "pv", "fv", "due", "guess"])?
        else {
            return Err(self.fail(
                449,
                "Rate requires payment periods, payment amount, and present value",
            ));
        };
        let periods = self.financial_number(periods)?;
        let payment = self.financial_number(payment)?;
        let present = self.financial_number(present)?;
        let future = self.financial_number(future.unwrap_or(Value::Empty))?;
        let due = self.financial_due(due)?;
        let guess = self.financial_number(guess.unwrap_or(Value::Double(0.1)))?;
        crate::financial::annuity_rate(periods, payment, present, future, due, guess)
            .map(Value::Double)
            .map_err(|fault| self.fault(fault))
    }

    fn cash_flows(
        &mut self,
        values: Value,
    ) -> Result<impl DoubleEndedIterator<Item = f64> + ExactSizeIterator + use<>, RuntimeError>
    {
        let Value::Array(values) = values else {
            return Err(self.fail(13, "Cash flows require a Double array"));
        };
        if values.element != Type::Double {
            return Err(self.fail(13, "Cash flows require a Double array"));
        }
        let &[(first, last)] = values.bounds.as_slice() else {
            return Err(self.fail(5, "Cash flows require a one-dimensional array"));
        };
        let count = usize::try_from(i64::from(last) - i64::from(first) + 1)
            .map_err(|_| self.fail(28, "Execution limit exceeded"))?;
        self.remaining = self
            .remaining
            .checked_sub(count)
            .ok_or_else(|| self.fail(28, "Execution limit exceeded"))?;
        Ok((0..count).map(move |offset| {
            let index = (i64::from(first) + offset as i64) as i32;
            let Value::Double(value) = values.get(&[index]).expect("valid Double array index")
            else {
                unreachable!();
            };
            value
        }))
    }

    fn clock_value(&self, function: ClockFunction) -> Result<Value, RuntimeError> {
        let (days, seconds) = self.host.local_clock();
        if !(0. ..86_400.).contains(&seconds) {
            return Err(self.fail(5, "Invalid local clock time"));
        }
        let day = f64::from(days);
        let time = seconds.trunc() / 86_400.;
        let serial = match function {
            ClockFunction::Date => day,
            ClockFunction::DateText => {
                return crate::date::clock_date_text(day, self.regional.hijri)
                    .map(Value::Text)
                    .map_err(|fault| self.fault(fault));
            }
            ClockFunction::Time => time,
            ClockFunction::TimeText => {
                let seconds = seconds as u32;
                return Ok(Value::Text(format!(
                    "{:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60,
                )));
            }
            ClockFunction::Now => day + if days < 0 { -time } else { time },
            ClockFunction::Timer => {
                let seconds = if cfg!(target_os = "macos") {
                    seconds.trunc()
                } else {
                    seconds
                };
                return Ok(Value::Single(seconds as f32));
            }
        };
        crate::date::validate(serial)
            .map(Value::Date)
            .map_err(|fault| self.fault(fault))
    }

    fn randomize(&mut self, seed: Option<Value>) -> Result<(), RuntimeError> {
        let seed = seed.map(|seed| self.scalar(seed)).transpose()?;
        let bits = if let Some(seed) =
            seed.filter(|seed| !matches!(seed, Value::Empty | Value::Missing))
        {
            let Value::Double(seed) = self.coerce(seed, &Type::Double)? else {
                unreachable!()
            };
            // Mac Excel mixes the low word of a numeric seed. Keep the
            // established high-word sequence on other platforms.
            let shift = if cfg!(target_os = "macos") { 0 } else { 32 };
            (seed.to_bits() >> shift) as u32
        } else {
            let Value::Single(seconds) = self.clock_value(ClockFunction::Timer)? else {
                unreachable!()
            };
            seconds.to_bits()
        };
        let middle = (bits ^ (bits >> 16)) & 0xffff;
        self.random_seed = (middle << 8) | (self.random_seed & 0xff);
        Ok(())
    }

    fn random_value(&mut self, number: f32) -> Value {
        if number < 0. {
            let bits = number.to_bits();
            self.random_seed = bits.wrapping_add(bits >> 24) & 0xff_ffff;
        }
        if number != 0. {
            self.random_seed = self
                .random_seed
                .wrapping_mul(0x43fd_43fd)
                .wrapping_add(0xc3_9ec3)
                & 0xff_ffff;
        }
        Value::Single(self.random_seed as f32 / 16_777_216.)
    }

    fn math(&mut self, function: MathFunction, value: Value) -> Result<Value, RuntimeError> {
        use MathFunction::*;
        let scalar = self.scalar(value)?;
        let Value::Double(number) = self.coerce(scalar, &Type::Double)? else {
            unreachable!();
        };
        let result = match function {
            Atn => number.atan(),
            Cos => number.cos(),
            Exp => number.exp(),
            Log if number > 0. => number.ln(),
            Sin => number.sin(),
            Sqr if number >= 0. => number.sqrt(),
            Tan => number.tan(),
            Log | Sqr => return Err(self.fail(5, "Invalid procedure call or argument")),
        };
        if !result.is_finite() {
            return Err(self.fail(6, "Overflow"));
        }
        Ok(Value::Double(result))
    }

    fn rgb(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(red), Some(green), Some(blue)] =
            self.bind_intrinsic_arguments(arguments, &["red", "green", "blue"])?
        else {
            return Err(self.fail(449, "RGB requires red, green and blue"));
        };
        let mut component = |value| {
            let value = self.scalar(value)?;
            let Value::Long(number) = self.coerce(value, &Type::Long)? else {
                unreachable!()
            };
            if number < 0 {
                return Err(self.fail(5, "RGB components cannot be negative"));
            }
            Ok(number.min(255))
        };
        Ok(Value::Long(
            component(red)? | component(green)? << 8 | component(blue)? << 16,
        ))
    }

    fn qb_color(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        const COLORS: [i32; 16] = [
            0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0,
            0x808080, 0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff,
        ];
        let [Some(color)] = self.bind_intrinsic_arguments(arguments, &["color"])? else {
            return Err(self.fail(449, "QBColor requires a color number"));
        };
        let color = self.scalar(color)?;
        let Value::Integer(index) = self.coerce(color, &Type::Integer)? else {
            unreachable!()
        };
        COLORS
            .get(index as usize)
            .copied()
            .map(Value::Long)
            .ok_or_else(|| self.fail(5, "QBColor expects a number from 0 to 15"))
    }

    fn call_by_name(&mut self, mut arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let mut actual = if arguments.len() > 3 {
            arguments.split_off(3)
        } else {
            Vec::new()
        };
        if arguments
            .iter()
            .any(|argument| matches!(argument, Argument::Named(..)))
            && !actual.is_empty()
        {
            return Err(self.fail(
                450,
                "Named CallByName arguments cannot precede member arguments",
            ));
        }
        let [Some(receiver), Some(name), Some(mode)] =
            self.bind_intrinsic_arguments(arguments, &["object", "procname", "calltype"])?
        else {
            return Err(self.fail(449, "CallByName requires Object, ProcName, and CallType"));
        };
        let name = self.scalar(name)?;
        let Value::Text(name) = self.coerce(name, &Type::String)? else {
            return Err(self.fail(5, "Invalid CallByName member name"));
        };
        let name = name.to_lowercase();
        let mode = self.scalar(mode)?;
        let Value::Long(mode) = self.coerce(mode, &Type::Long)? else {
            unreachable!()
        };
        let property = match mode {
            1 => None,
            2 => Some(PropertyKind::Get),
            4 => Some(PropertyKind::Let),
            8 => Some(PropertyKind::Set),
            _ => return Err(self.fail(5, "Invalid CallByName call type")),
        };
        let value = match property {
            Some(PropertyKind::Let | PropertyKind::Set) => {
                let argument = actual
                    .pop()
                    .ok_or_else(|| self.fail(449, "Property value is required"))?;
                let value = self.read_argument(argument)?;
                if value == Value::Missing {
                    return Err(self.fail(449, "Property value is required"));
                }
                Some(if property == Some(PropertyKind::Let) {
                    let keeps_object = match (&receiver, &value) {
                        (Value::Object(receiver), Value::Object(source)) => self
                            .host
                            .object_setter_receiver_class(&name, *source)
                            .is_some_and(|class| self.host.object_supports_type(*receiver, class)),
                        _ => false,
                    };
                    if keeps_object {
                        value
                    } else {
                        self.scalar(value)?
                    }
                } else if value.is_object() {
                    value
                } else {
                    return Err(self.fail(424, "Object required"));
                })
            }
            _ => None,
        };
        if let Value::Instance(instance) = receiver {
            self.instance_session(&instance)?;
            if instance.0.err_object {
                if property.is_none() && name == "raise" {
                    let args = actual.into_iter().map(|argument| self.read_argument(argument))
                        .collect::<Result<Vec<_>, _>>()?;
                    return Err(self.raise_error(&args)?);
                }
                if !actual.is_empty() {
                    return Err(self.fail(450, format!("Wrong argument count for Err.{name}")));
                }
                return match (property, value) {
                    (Some(PropertyKind::Let), Some(value)) => {
                        self.set_err_property(&name, value).map(|()| Value::Empty)
                    }
                    (Some(PropertyKind::Get), None) if !matches!(name.as_str(), "clear" | "raise") =>
                        self.read_err_member(&name),
                    (None, None) if name == "clear" => self.read_err_member(&name),
                    _ => Err(self.fail(438, "Unsupported Err member call type")),
                };
            }
            if instance.0.user_forms_collection {
                return match (name.as_str(), property) {
                    ("item" | "count", Some(PropertyKind::Get)) | ("add", None) => {
                        self.invoke_user_forms_member(&name, actual)
                    }
                    _ => Err(self.fail(438, "Unsupported UserForms call type")),
                };
            }
            if instance.0.form_state.is_some() {
                self.load_user_form(instance.clone())?;
            }
            if let Some(regexp) = &instance.0.regexp {
                return match value {
                    Some(value) if property == Some(PropertyKind::Let) => {
                        self.set_regexp_member(regexp, &name, actual, value)?;
                        Ok(Value::Empty)
                    }
                    None => self.regexp_member(regexp, &name, actual),
                    _ => Err(self.fail(438, "RegExp properties do not accept object references")),
                };
            }
            if let Some(dictionary) = &instance.0.dictionary {
                return match (property, value) {
                    (Some(PropertyKind::Let | PropertyKind::Set), Some(value)) => {
                        self.set_dictionary_member(dictionary, &name, actual, value)?;
                        Ok(Value::Empty)
                    }
                    (Some(PropertyKind::Get), None) if matches!(name.as_str(), "item" | "count" | "comparemode" | "keys" | "items") =>
                        self.dictionary_member(dictionary, &name, actual),
                    (None, None) if matches!(name.as_str(), "add" | "exists" | "remove" | "removeall" | "keys" | "items") =>
                        self.dictionary_member(dictionary, &name, actual),
                    _ => Err(self.fail(438, "Unsupported Dictionary call type")),
                };
            }
            if let Some(entries) = &instance.0.collection {
                let supported = match name.as_str() {
                    "item" | "count" => property == Some(PropertyKind::Get),
                    "add" | "remove" => property.is_none(),
                    _ => false,
                };
                return if supported {
                    self.collection_member(entries, &name, actual)
                } else {
                    Err(self.fail(438, "Unsupported Collection call type"))
                };
            }
            let module = Rc::clone(&instance.0.module.code);
            let interface = instance.1.clone();
            let procedure = if let Some(interface) = &interface {
                let exposed = interface.module.procedures.iter().any(|prototype| {
                    prototype.name == name && prototype.property == property && !prototype.private
                }) || (property.is_some() && interface.exposes_field(&name));
                let implementation = interface.implementation(&name);
                exposed.then(|| module.procedures.iter().find(|procedure| {
                    procedure.name == implementation && procedure.property == property
                })).flatten()
            } else {
                module.procedures.iter().find(|procedure| {
                    procedure.name == name && procedure.property == property && !procedure.private
                })
            };
            if let Some(procedure) = procedure {
                return match value {
                    Some(value) => self.invoke_class_setter(instance, procedure, actual, value),
                    None => self.call_on_instance(instance, procedure, actual),
                };
            }
            if property.is_some()
                && actual.is_empty()
                && let Some(slot) = self.class_field(&instance, &name)?
                && module
                    .declarations
                    .iter()
                    .any(|field| field.name == name && field.public)
            {
                return match value {
                    Some(value) => {
                        self.assign_field_slot(slot, value, property == Some(PropertyKind::Set))?;
                        Ok(Value::Empty)
                    }
                    None => self.read_slot(&slot),
                };
            }
            if instance.0.form_state.is_some() && interface.is_none() {
                if matches!(name.as_str(), "show" | "hide") && property.is_some() {
                    return Err(self.fail(438, "UserForm visibility methods require vbMethod"));
                }
                let identity = instance.0.form_load_order.get();
                if property == Some(PropertyKind::Let) {
                    let value = value.unwrap();
                    let arguments = actual.into_iter()
                        .map(|argument| self.read_argument(argument))
                        .collect::<Result<Vec<_>, _>>()?;
                    if self.assign_designer_member(identity, &name, &arguments, value)? {
                        return Ok(Value::Empty);
                    }
                } else if value.is_none()
                    && let Some(value) = self.invoke_designer_member(instance, &name, actual)?
                {
                    return Ok(value);
                }
            }
        } else {
            let receiver = self.object(receiver)?;
            let arguments = actual
                .into_iter()
                .map(|argument| self.read_argument(argument))
                .collect::<Result<Vec<_>, _>>()?;
            return match value {
                Some(value) => {
                    let value = if property == Some(PropertyKind::Let) {
                        self.coerce_host_property_value(receiver, &name, value)?
                    } else {
                        value
                    };
                    self.host
                        .set_member(receiver, &name, &arguments, value)
                        .map_err(|error| self.host_error(error))?;
                    Ok(Value::Empty)
                }
                None => self.call_host_member(receiver, &name, &arguments),
            };
        }
        Err(self.fail(
            438,
            format!("Class does not expose member {name} for this call type"),
        ))
    }

    fn round_number(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(number), places] =
            self.bind_intrinsic_arguments(arguments, &["number", "numdigitsafterdecimal"])?
        else {
            return Err(self.fail(449, "Round requires Number"));
        };
        let places = match places {
            Some(value) => {
                let value = self.scalar(value)?;
                let Value::Long(places) = self.coerce(value, &Type::Long)? else {
                    unreachable!()
                };
                if places < 0 {
                    return Err(self.fail(5, "Round requires nonnegative decimal places"));
                }
                places
            }
            None => 0,
        };
        let number = self.scalar(number)?;
        let round_float = |value: f64| -> Result<f64, RuntimeError> {
            if places > 22 {
                return Err(self.fail(
                    5,
                    "Round accepts at most 22 places for floating-point values",
                ));
            }
            let scale = 10_f64.powi(places);
            let scaled = value * scale;
            if scaled.abs() >= 4_503_599_627_370_496. {
                Ok(value)
            } else {
                Ok(scaled.round_ties_even() / scale)
            }
        };
        Ok(match number {
            Value::Null
            | Value::Byte(_)
            | Value::Integer(_)
            | Value::Long(_)
            | Value::LongLong(_) => number,
            Value::Empty => Value::Integer(0),
            Value::Boolean(value) => Value::Integer(-i16::from(value)),
            Value::Date(value) => Value::Date(
                crate::date::validate(round_float(value)?).map_err(|fault| self.fault(fault))?,
            ),
            Value::Decimal(value) => Value::Decimal(value.round_dp(places.min(28) as u32)),
            Value::Currency(value) => {
                let value = rust_decimal::Decimal::new(value, 4);
                self.coerce(
                    Value::Decimal(value.round_dp(places.min(4) as u32)),
                    &Type::Currency,
                )?
            }
            Value::Single(value) => Value::Single(round_float(f64::from(value))? as f32),
            value => {
                let Value::Double(value) = self.coerce(value, &Type::Double)? else {
                    unreachable!()
                };
                Value::Double(round_float(value)?)
            }
        })
    }

    fn partition(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(number), Some(start), Some(stop), Some(interval)] =
            self.bind_intrinsic_arguments(arguments, &["number", "start", "stop", "interval"])?
        else {
            return Err(self.fail(449, "Partition requires Number, Start, Stop, and Interval"));
        };
        let values = [
            self.scalar(number)?,
            self.scalar(start)?,
            self.scalar(stop)?,
            self.scalar(interval)?,
        ];
        if values.contains(&Value::Null) {
            return Ok(Value::Null);
        }
        let [number, start, stop, interval] = values;
        let int = |value| match self.coerce(value, &Type::Long)? {
            Value::Long(value) => Ok(i64::from(value)),
            _ => unreachable!(),
        };
        let (number, start, stop, interval) =
            (int(number)?, int(start)?, int(stop)?, int(interval)?);
        if start < 0 || stop <= start || interval < 1 {
            return Err(self.fail(5, "Invalid Partition range or interval"));
        }
        let (first, last) = if interval == 1 {
            (Some(number), Some(number))
        } else if number < start {
            (None, Some(start - 1))
        } else if number > stop {
            (Some(stop + 1), None)
        } else {
            let first = start + (number - start) / interval * interval;
            (Some(first), Some(stop.min(first + interval - 1)))
        };
        let width = (stop + 1)
            .to_string()
            .len()
            .max((start - 1).to_string().len());
        let format_bound = |bound: Option<i64>| {
            let value = bound.map(|bound| bound.to_string()).unwrap_or_default();
            format!("{value:>width$}")
        };
        Ok(Value::Text(format!(
            "{}:{}",
            format_bound(first),
            format_bound(last)
        )))
    }

    fn string_conversion(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(value), Some(conversion), lcid] =
            self.bind_intrinsic_arguments(arguments, &["string", "conversion", "lcid"])?
        else {
            return Err(self.fail(449, "StrConv requires String and Conversion"));
        };
        let value = self.scalar(value)?;
        if value == Value::Null {
            return Ok(Value::Null);
        }
        let conversion = self.scalar(conversion)?;
        let Value::Integer(conversion) = self.coerce(conversion, &Type::Integer)? else {
            unreachable!()
        };
        let flags = u8::try_from(conversion)
            .map_err(|_| self.fault(crate::string_conversion::INVALID_CONVERSION))?;
        let lcid = match lcid {
            Some(lcid) => {
                let lcid = self.scalar(lcid)?;
                let Value::Long(lcid) = self.coerce(lcid, &Type::Long)? else {
                    unreachable!()
                };
                lcid
            }
            None => 0,
        };
        let locale = if lcid == 0 {
            crate::collation::system_locale(self.host.comparison_locale())
        } else {
            Some(
                crate::collation::locale_for_lcid(lcid as u32)
                    .ok_or_else(|| self.fail(5, "Unsupported StrConv locale identifier"))?,
            )
        };
        if flags == 64 {
            return self.ansi_to_unicode(value);
        }
        if flags == 128 {
            let value = self.coerce(value, &Type::String)?;
            return crate::string_conversion::to_ansi(&value, self.ansi_encoding()?)
                .map_err(|fault| self.fault(fault));
        }
        if flags & 192 != 0 {
            return Err(self.fault(crate::string_conversion::INVALID_CONVERSION));
        }
        let value = self.coerce(value, &Type::String)?;
        crate::string_conversion::convert_text(&value, flags, locale.as_ref())
            .map_err(|fault| self.fault(fault))
    }

    fn ansi_to_unicode(&mut self, value: Value) -> Result<Value, RuntimeError> {
        let bytes = if let Value::Array(array) = value {
            array.to_byte_string().map_err(|fault| self.fault(fault))?
        } else {
            self.coerce(value, &Type::String)?
                .string_bytes()
                .into_owned()
        };
        let (text, _) = self.ansi_encoding()?.decode_without_bom_handling(&bytes);
        if text.len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(Value::Text(text.into_owned()))
    }

    fn ansi_encoding(&self) -> Result<&'static encoding_rs::Encoding, RuntimeError> {
        codepage::to_encoding_no_replacement(self.host.ansi_code_page())
            .ok_or_else(|| self.fail(5, "Unsupported VBA ANSI code page"))
    }

    fn input_box(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [
            prompt,
            title,
            default,
            x_pos,
            y_pos,
            help_file,
            help_context,
        ] = self.bind_intrinsic_arguments(
            arguments,
            &[
                "prompt", "title", "default", "xpos", "ypos", "helpfile", "context",
            ],
        )?;
        let prompt = prompt.ok_or_else(|| self.fail(449, "InputBox requires Prompt"))?;
        if help_file.is_some() != help_context.is_some() {
            return Err(self.fail(5, "InputBox requires HelpFile and Context together"));
        }
        let mut text = |value| self.dialog_text("InputBox", value);
        let prompt = text(prompt)?;
        let title = title.map(&mut text).transpose()?;
        let default_text = default.map(&mut text).transpose()?.unwrap_or_default();
        let help_file = help_file.map(text).transpose()?;
        let mut long = |value| self.dialog_long(value);
        let request = InputBoxRequest {
            prompt,
            title,
            default_text,
            x_pos_twips: x_pos.map(&mut long).transpose()?,
            y_pos_twips: y_pos.map(&mut long).transpose()?,
            help_file,
            help_context: help_context.map(long).transpose()?,
        };
        let response = self
            .host
            .input_box(request)
            .map_err(|error| self.host_error(error))?;
        let text = response.as_deref().unwrap_or_default();
        let line = text.split(['\r', '\n']).next().unwrap_or_default();
        Ok(Value::from_utf16(line.encode_utf16().take(254).collect()))
    }

    fn message_box(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [prompt, buttons, title, help_file, help_context] = self.bind_intrinsic_arguments(
            arguments,
            &["prompt", "buttons", "title", "helpfile", "context"],
        )?;
        let prompt = prompt.ok_or_else(|| self.fail(449, "MsgBox requires Prompt"))?;
        if help_file.is_some() != help_context.is_some() {
            return Err(self.fail(5, "MsgBox requires HelpFile and Context together"));
        }
        let request = MessageBoxRequest {
            prompt: self.dialog_text("MsgBox", prompt)?,
            style: buttons
                .map(|value| self.dialog_long(value))
                .transpose()?
                .unwrap_or(0),
            title: title
                .map(|value| self.dialog_text("MsgBox", value))
                .transpose()?,
            help_file: help_file
                .map(|value| self.dialog_text("MsgBox", value))
                .transpose()?,
            help_context: help_context
                .map(|value| self.dialog_long(value))
                .transpose()?,
        };
        self.host
            .message_box(request)
            .map(|result| Value::Long(result as i32))
            .map_err(|error| self.host_error(error))
    }

    fn dialog_text(&mut self, function: &str, value: Value) -> Result<String, RuntimeError> {
        let value = self.scalar(value)?;
        match self.coerce(value, &Type::String)? {
            Value::Text(text) => Ok(text),
            _ => Err(self.fail(
                5,
                format!("{function} requires well-formed UTF-16 dialog text"),
            )),
        }
    }

    fn dialog_long(&mut self, value: Value) -> Result<i32, RuntimeError> {
        let value = self.scalar(value)?;
        let Value::Long(value) = self.coerce(value, &Type::Long)? else {
            unreachable!("Long coercion produces a Long");
        };
        Ok(value)
    }

    fn repeat_character(
        &mut self,
        name: &str,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let [Some(count), Some(character)] =
            self.bind_intrinsic_arguments(arguments, &["number", "character"])?
        else {
            return Err(self.fail(449, "String requires Number and Character"));
        };
        let count = self.scalar(count)?;
        let character = self.scalar(character)?;
        if count == Value::Null || character == Value::Null {
            return self.null_string_result(name);
        }
        let count = self.substring_quantity(count)?;
        let unit = match character {
            Value::Text(_) | Value::Utf16(_) | Value::ByteString(_) => character
                .utf16()
                .first()
                .copied()
                .ok_or_else(|| self.fail(5, "String requires a non-empty character argument"))?,
            other => {
                let Value::Long(number) = self.coerce(other, &Type::Long)? else {
                    unreachable!()
                };
                let bytes = [number as u8];
                let (character, invalid) =
                    self.ansi_encoding()?.decode_without_bom_handling(&bytes);
                if invalid {
                    return Err(
                        self.fail(5, "String character code is invalid for the ANSI code page")
                    );
                }
                character
                    .encode_utf16()
                    .next()
                    .ok_or_else(|| self.fail(5, "Missing character code"))?
            }
        };
        let unit_bytes = char::from_u32(u32::from(unit)).map_or(2, |ch| ch.len_utf8());
        if count > MAX_TEXT_BYTES / unit_bytes {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(Value::from_utf16(vec![unit; count]))
    }

    fn date_serial(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let time = matches!(intrinsic, Intrinsic::TimeSerial);
        let parameters = if time {
            ["hour", "minute", "second"]
        } else {
            ["year", "month", "day"]
        };
        let [Some(first), Some(second), Some(third)] =
            self.bind_intrinsic_arguments(arguments, &parameters)?
        else {
            return Err(self.fail(449, "Three date or time components are required"));
        };
        let mut part = |value| {
            let value = self.scalar(value)?;
            let Value::Integer(part) = self.coerce(value, &Type::Integer)? else {
                unreachable!();
            };
            Ok(part)
        };
        let (first, second, third) = (part(first)?, part(second)?, part(third)?);
        if time {
            let seconds = i32::from(first) * 3600 + i32::from(second) * 60 + i32::from(third);
            return Ok(Value::Date(f64::from(seconds) / 86_400.0));
        }
        crate::date::from_parts(
            first,
            second,
            third,
            self.regional.hijri,
            self.regional.two_digit_year_max(),
        )
        .map(Value::Date)
        .map_err(|fault| self.fault(fault))
    }

    fn date_add(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(interval), Some(count), Some(date)] =
            self.bind_intrinsic_arguments(arguments, &["interval", "number", "date"])?
        else {
            return Err(self.fail(449, "DateAdd requires interval, number, and date"));
        };
        let interval = self.scalar(interval)?;
        let count = self.scalar(count)?;
        let date = self.scalar(date)?;
        let interval = self.string_argument(interval)?;
        let Value::Long(count) = self.coerce(count, &Type::Long)? else {
            unreachable!();
        };
        let Value::Date(serial) = self.coerce(date, &Type::Date)? else {
            unreachable!();
        };
        crate::date::add(&interval, count, serial, self.regional.hijri)
            .map(Value::Date)
            .map_err(|fault| self.fault(fault))
    }

    fn format_named(
        &mut self,
        string_result: bool,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let [Some(value), style, first_day, first_week] = self.bind_intrinsic_arguments(
            arguments,
            &["expression", "format", "firstdayofweek", "firstweekofyear"],
        )?
        else {
            return Err(self.fail(449, "Format requires an expression"));
        };
        let first_day = self.first_day_of_week(first_day)?;
        let min_days = self.first_week_days(first_week)?;
        let value = self.scalar(value)?;
        let picture_value = style
            .map(|style| self.string_value(style))
            .transpose()?
            .unwrap_or_else(|| Value::Text(String::new()));
        let units = picture_value.utf16();
        let Value::Text(full_picture) = &picture_value else {
            if value == Value::Null && string_result {
                return Err(self.fail(94, "Invalid use of Null"));
            }
            if let Some(picture) = crate::format_picture::NumericPicture::parse_units(&units) {
                return self.format_numeric_picture(value, &picture);
            }
            if let Some(picture) = crate::format_picture::TextPicture::parse(&units) {
                let value = if value == Value::Null {
                    value
                } else {
                    self.coerce(value, &Type::String)?
                };
                return picture
                    .format(&value, &self.regional, self.host.windows_format_conventions())
                    .map_err(|fault| self.fault(fault));
            }
            if value == Value::Null {
                return Ok(Value::Null);
            }
            return self.format_date_picture(
                value,
                &units[..units.len().min(257)],
                first_day,
                min_days,
            );
        };
        let end = full_picture
            .char_indices()
            .nth(257)
            .map_or(full_picture.len(), |(i, _)| i);
        let style = &full_picture[..end];
        if value == Value::Null {
            if string_result {
                return Err(self.fail(94, "Invalid use of Null"));
            }
            if let Some(picture) = crate::format_picture::NumericPicture::parse_units(&units) {
                return self.format_numeric_picture(value, &picture);
            }
            if let Some(picture) = crate::format_picture::TextPicture::parse(&units) {
                return picture
                    .format(&value, &self.regional, self.host.windows_format_conventions())
                    .map_err(|fault| self.fault(fault));
            }
            return Ok(Value::Null);
        }
        let picture = style;
        let style = picture.to_ascii_lowercase();
        let date_style = match style.as_str() {
            "general date" => Some(0),
            "long date" => Some(1),
            "short date" => Some(2),
            "long time" => Some(3),
            "short time" => Some(4),
            _ => None,
        };
        if let Some(date_style) = date_style {
            let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
                unreachable!()
            };
            return crate::date::format_datetime_for_host(serial, date_style, &self.regional, self.host.windows_format_conventions())
                .map(Value::Text)
                .map_err(|fault| self.fault(fault));
        }
        if style == "medium date" {
            let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
                unreachable!()
            };
            return crate::date::format_medium_date(
                serial,
                &self.regional,
                self.host.windows_format_conventions(),
            )
            .map(Value::Text)
            .map_err(|fault| self.fault(fault));
        }
        if style == "medium time" {
            let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
                unreachable!()
            };
            return Ok(Value::Text(crate::date::format_medium_time(
                serial,
                &self.regional,
            )));
        }
        use crate::regional::NumberStyle;

        let style = if crate::format_picture::only_bracket_directives(picture) {
            "general number"
        } else {
            style.as_str()
        };
        let number_style = match style {
            "currency" => NumberStyle::Currency,
            "percent" => NumberStyle::Percent,
            "general number" | "fixed" | "standard" => NumberStyle::Number,
            "scientific" => {
                let picture = crate::format_picture::NumericPicture::parse("0.00E+00")
                    .expect("valid scientific Format picture");
                return self.format_numeric_picture(value, &picture);
            }
            "" if value.worksheet_number().is_some() && !matches!(value, Value::Date(_)) => {
                NumberStyle::Number
            }
            "" => return self.coerce(value, &Type::String),
            "yes/no" | "true/false" | "on/off" => {
                let enabled = self
                    .regional
                    .boolean(value)
                    .map_err(|fault| self.fault(fault))?;
                #[cfg(windows)]
                if self.host.windows_format_conventions()
                    && let Some(rendered) = self.regional.system_boolean_picture(enabled, style)
                {
                    return Ok(Value::Text(rendered));
                }
                let (off, on) = match style {
                    "yes/no" => ("No", "Yes"),
                    "true/false" => ("False", "True"),
                    _ => ("Off", "On"),
                };
                return Ok(Value::Text(if enabled { on } else { off }.into()));
            }
            _ => {
                if let Some(picture) = crate::format_picture::NumericPicture::parse_units(&units) {
                    return self.format_numeric_picture(value, &picture);
                }
                if let Some(picture) = crate::format_picture::TextPicture::parse(&units) {
                    let value = self.coerce(value, &Type::String)?;
                    return picture
                        .format(&value, &self.regional, self.host.windows_format_conventions())
                        .map_err(|fault| self.fault(fault));
                }
                return self.format_date_picture(
                    value,
                    &units[..units.len().min(257)],
                    first_day,
                    min_days,
                );
            }
        };
        let (value, numeric) = self.format_number_input(value)?;
        if !numeric {
            return Ok(value);
        }
        let rendered = match style {
            "" | "general number" => crate::format_picture::general_number(
                &value,
                self.host.windows_format_conventions(),
            )
            .map_err(|fault| self.fault(fault))?,
            _ => value
                .format_fixed(2, style == "percent")
                .map_err(|fault| self.fault(fault))?,
        };
        Ok(Value::Text(self.regional.format_number_with_sign(
            &rendered,
            number_style,
            true,
            if style == "currency" { None } else { Some(false) },
            matches!(style, "currency" | "standard"),
        )))
    }

    fn format_numeric_picture(
        &mut self,
        value: Value,
        picture: &crate::format_picture::NumericPicture,
    ) -> Result<Value, RuntimeError> {
        let (value, numeric) = if value == Value::Null {
            (value, true)
        } else {
            self.format_number_input(value)?
        };
        if !numeric {
            return Ok(value);
        }
        picture
            .format_units(&value, &self.regional)
            .map(|value| value.unwrap_or(Value::Null))
            .map_err(|fault| self.fault(fault))
    }

    fn format_date_picture(
        &mut self,
        value: Value,
        units: &[u16],
        first_day: u32,
        min_days: u32,
    ) -> Result<Value, RuntimeError> {
        let Some(picture) = crate::date::DatePicture::parse_units(units) else {
            #[cfg(windows)]
            if self.host.windows_format_conventions()
                && let Value::Date(serial) = &value
                && let Some(rendered) = self.regional.system_date_picture(*serial, units, first_day, min_days)
            {
                return Ok(Value::from_utf16(rendered));
            }
            return Err(self.fail(5, "Unsupported VBA Format picture"));
        };
        let Value::Date(serial) = self.coerce(value, &Type::Date)? else {
            unreachable!()
        };
        picture
            .format_units(
                serial,
                &self.regional,
                first_day,
                min_days,
                self.host.windows_format_conventions(),
            )
            .map_err(|fault| self.fault(fault))
    }

    fn environment_value(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let named = arguments.iter().any(|argument| matches!(argument, Argument::Named(..)));
        let [name, index] = self.bind_intrinsic_arguments(arguments, &["envstring", "number"])?;
        let selector = match (name, index) {
            (Some(value), None) if named => {
                let value = self.scalar(value)?;
                self.coerce(value, &Type::String)?
            }
            (Some(value), None) => {
                let value = self.scalar(value)?;
                match value {
                    Value::Text(_) | Value::Utf16(_) | Value::ByteString(_) => value,
                    value => self.coerce(value, &Type::Long)?,
                }
            }
            (None, Some(value)) => {
                let value = self.scalar(value)?;
                self.coerce(value, &Type::Long)?
            }
            (None, None) => return Err(self.fail(449, "Environ requires a name or position")),
            _ => return Err(self.fail(450, "Specify one Environ argument")),
        };
        self.host.global("environ", &[selector])
            .map_err(|error| self.host_error(error))?
            .ok_or_else(|| self.fail(5, "The host does not have a VBA environment table"))
    }

    fn format_number_input(&self, value: Value) -> Result<(Value, bool), RuntimeError> {
        if !value.is_string() {
            return Ok((value, true));
        }
        let normalized = self.regional_input(value.clone(), &Type::Double).and_then(|parsed| {
            parsed.number().map_err(|fault| self.fault(fault))?;
            Ok(parsed)
        });
        match normalized {
            Ok(parsed) => Ok((parsed, true)),
            Err(error) if error.number == 13 => Ok((value, false)),
            Err(error) => Err(error),
        }
    }

    fn format_datetime(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(date), style] =
            self.bind_intrinsic_arguments(arguments, &["date", "namedformat"])?
        else {
            return Err(self.fail(449, "FormatDateTime requires a date"));
        };
        let date = self.scalar(date)?;
        let Value::Date(serial) = self.coerce(date, &Type::Date)? else {
            unreachable!()
        };
        let style = style
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(0);
        crate::date::format_datetime_for_host(serial, style, &self.regional, self.host.windows_format_conventions())
            .map(Value::Text)
            .map_err(|fault| self.fault(fault))
    }

    fn format_number(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let [Some(expression), digits, leading, parentheses, grouping] = self
            .bind_intrinsic_arguments(
                arguments,
                &[
                    "expression",
                    "numdigitsafterdecimal",
                    "includeleadingdigit",
                    "useparensfornegativenumbers",
                    "groupdigits",
                ],
            )?
        else {
            return Err(self.fail(449, "A numeric expression is required"));
        };
        let currency = matches!(intrinsic, Intrinsic::FormatCurrency);
        let default_digits = if currency {
            self.regional.currency_digits()
        } else {
            self.regional.number_digits()
        };
        let digits = match digits
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(-1)
        {
            -1 => default_digits,
            digits @ 0..=99 => digits as u32,
            _ => return Err(self.fail(5, "Invalid number of fractional digits")),
        };
        let leading = self.format_flag(leading)?.unwrap_or_else(|| self.regional.number_leading_zero());
        let parentheses = self.format_flag(parentheses)?;
        let grouping = self.format_flag(grouping)?.unwrap_or(true);
        let value = self.scalar(expression)?;
        let target = if currency {
            Type::Currency
        } else {
            Type::Double
        };
        let value = self.regional_input(value, &target)?;
        let rendered = value
            .format_fixed(digits, matches!(intrinsic, Intrinsic::FormatPercent))
            .map_err(|fault| self.fault(fault))?;
        Ok(Value::Text(self.regional.format_number_with_sign(
            &rendered,
            match intrinsic {
                Intrinsic::FormatCurrency => crate::regional::NumberStyle::Currency,
                Intrinsic::FormatPercent => crate::regional::NumberStyle::Percent,
                _ => crate::regional::NumberStyle::Number,
            },
            leading,
            parentheses,
            grouping,
        )))
    }

    fn format_flag(&mut self, value: Option<Value>) -> Result<Option<bool>, RuntimeError> {
        match value
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(-2)
        {
            -2 => Ok(None),
            -1 => Ok(Some(true)),
            0 => Ok(Some(false)),
            _ => Err(self.fail(5, "Invalid formatting option")),
        }
    }

    fn first_day_of_week(&mut self, first_day: Option<Value>) -> Result<u32, RuntimeError> {
        match first_day
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(1)
        {
            0 => Ok(self.regional.week_defaults().0),
            day @ 1..=7 => Ok((day - 1) as u32),
            _ => Err(self.fail(5, "Invalid first day of week")),
        }
    }

    fn first_week_days(&mut self, first_week: Option<Value>) -> Result<u32, RuntimeError> {
        match first_week
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(1)
        {
            0 => Ok(self.regional.week_defaults().1),
            1 => Ok(1),
            2 => Ok(4),
            3 => Ok(7),
            _ => Err(self.fail(5, "Invalid first week of year")),
        }
    }

    fn weekday(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(date), first_day] =
            self.bind_intrinsic_arguments(arguments, &["date", "firstdayofweek"])?
        else {
            return Err(self.fail(449, "Weekday requires a date"));
        };
        let date = self.scalar(date)?;
        if date == Value::Null {
            return Ok(Value::Null);
        }
        let Value::Date(date) = self.coerce(date, &Type::Date)? else {
            unreachable!()
        };
        crate::date::part("w", date, self.first_day_of_week(first_day)?, 1)
            .map(Value::Integer)
            .map_err(|fault| self.fault(fault))
    }

    fn calendar_name(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let weekday = matches!(intrinsic, Intrinsic::WeekdayName);
        let (part, abbreviated, start) = if weekday {
            let [part, abbreviated, start] = self.bind_intrinsic_arguments(
                arguments,
                &["weekday", "abbreviate", "firstdayofweek"],
            )?;
            (part, abbreviated, start)
        } else {
            let [part, abbreviated] =
                self.bind_intrinsic_arguments(arguments, &["month", "abbreviate"])?;
            (part, abbreviated, None)
        };
        let part =
            self.array_index(part.ok_or_else(|| self.fail(449, "A calendar index is required"))?)?;
        let abbreviated = match abbreviated {
            Some(value) => {
                let value = self.scalar(value)?;
                matches!(self.coerce(value, &Type::Boolean)?, Value::Boolean(true))
            }
            None => false,
        };
        match (weekday, part) {
            (true, 1..=7) => {
                let start = self.first_day_of_week(start.or(Some(Value::Integer(0))))?;
                Ok(Value::Text(
                    self.regional
                        .weekday_name((start + part as u32 - 1) % 7, abbreviated),
                ))
            }
            (false, 1..=12) => Ok(Value::Text(
                self.regional.month_name(part as u32, abbreviated),
            )),
            _ => Err(self.fail(5, "Invalid calendar index")),
        }
    }

    fn calendar_interval(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let (interval, date, end, first_day, first_week) =
            if matches!(intrinsic, Intrinsic::DateDiff) {
                let [interval, date, Some(end), day, week] = self.bind_intrinsic_arguments(
                    arguments,
                    &[
                        "interval",
                        "date1",
                        "date2",
                        "firstdayofweek",
                        "firstweekofyear",
                    ],
                )?
                else {
                    return Err(self.fail(449, "DateDiff requires two dates"));
                };
                (interval, date, Some(end), day, week)
            } else {
                let [interval, date, day, week] = self.bind_intrinsic_arguments(
                    arguments,
                    &["interval", "date", "firstdayofweek", "firstweekofyear"],
                )?;
                (interval, date, None, day, week)
            };
        let (Some(interval), Some(date)) = (interval, date) else {
            return Err(self.fail(449, "A calendar interval and date are required"));
        };
        let interval = self.string_argument(interval)?;
        let first_day = self.first_day_of_week(first_day)?;
        let min_days = self.first_week_days(first_week)?;
        let start = self.scalar(date)?;
        let Value::Date(start) = self.coerce(start, &Type::Date)? else {
            unreachable!()
        };
        match end {
            Some(end) => {
                let end = self.scalar(end)?;
                let Value::Date(end) = self.coerce(end, &Type::Date)? else {
                    unreachable!()
                };
                crate::date::difference(&interval, start, end, first_day, self.regional.hijri)
                    .map(Value::Long)
            }
            None => crate::date::calendar_part(
                &interval,
                start,
                first_day,
                min_days,
                self.regional.hijri,
            )
            .map(Value::Integer),
        }
        .map_err(|fault| self.fault(fault))
    }

    fn iif(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(condition), Some(when_true), Some(when_false)] =
            self.bind_intrinsic_arguments(arguments, &["expr", "truepart", "falsepart"])?
        else {
            return Err(self.fail(449, "IIf requires three arguments"));
        };
        let selected = self.condition_value(condition)?;
        Ok(if selected { when_true } else { when_false })
    }

    fn select_value(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let mut values = arguments
            .into_iter()
            .map(|argument| self.read_argument(argument))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter();
        if matches!(intrinsic, Intrinsic::Choose) {
            let Some(index) = values.next().filter(|_| values.len() != 0) else {
                return Err(self.fail(449, "Choose requires an index and at least one choice"));
            };
            let index = self.scalar(index)?;
            let Value::Single(index) = self.coerce(index, &Type::Single)? else {
                unreachable!();
            };
            let index = index.round_ties_even();
            if index < 1. || index as f64 > values.len() as f64 {
                return Ok(Value::Null);
            }
            return Ok(values.nth(index as usize - 1).unwrap_or(Value::Null));
        }
        if !values.len().is_multiple_of(2) {
            return Err(self.fail(5, "Switch requires condition and value pairs"));
        }
        let mut selected = None;
        while let Some(condition) = values.next() {
            let value = values.next().expect("Switch arguments are paired");
            let matched = self.condition_value(condition)?;
            if matched && selected.is_none() {
                selected = Some(value);
            }
        }
        Ok(selected.unwrap_or(Value::Null))
    }

    fn bind_intrinsic_arguments<const N: usize>(
        &mut self,
        arguments: Vec<Argument>,
        parameters: &[&str; N],
    ) -> Result<[Option<Value>; N], RuntimeError> {
        let mut values: [Option<Value>; N] = std::array::from_fn(|_| None);
        self.bind_argument_values(arguments, parameters, &mut values)?;
        Ok(values.map(|value| value.filter(|value| *value != Value::Missing)))
    }

    fn bind_argument_values(
        &mut self,
        arguments: Vec<Argument>,
        parameters: &[&str],
        values: &mut [Option<Value>],
    ) -> Result<(), RuntimeError> {
        let mut named = false;
        for (position, argument) in arguments.into_iter().enumerate() {
            let (index, actual) = match argument {
                Argument::Named(name, value) => {
                    named = true;
                    let index = parameters
                        .iter()
                        .position(|parameter| *parameter == name)
                        .ok_or_else(|| {
                            self.fail(448, format!("Named argument not found: {name}"))
                        })?;
                    (index, *value)
                }
                _ if named => {
                    return Err(self.fail(450, "Positional argument after named argument"));
                }
                value => (position, value),
            };
            let slot = values
                .get_mut(index)
                .ok_or_else(|| self.fail(450, "Wrong number of arguments"))?;
            if slot.is_some() {
                return Err(self.fail(
                    450,
                    format!("Argument specified twice: {}", parameters[index]),
                ));
            }
            *slot = Some(self.read_argument(actual)?);
        }
        Ok(())
    }

    fn string_comparison(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(left), Some(right), compare] =
            self.bind_intrinsic_arguments(arguments, &["string1", "string2", "compare"])?
        else {
            return Err(self.fail(449, "StrComp requires two strings"));
        };
        let text_compare = self.string_compare_mode(compare)?;
        let left = self.scalar(left)?;
        let right = self.scalar(right)?;
        if left == Value::Null || right == Value::Null {
            return Ok(Value::Null);
        }
        let left = self.coerce(left, &Type::String)?;
        let right = self.coerce(right, &Type::String)?;
        let order = left.string_order(&right, text_compare.then_some(&self.collator));
        Ok(Value::Integer(order as i16))
    }

    fn string_compare_mode(&mut self, compare: Option<Value>) -> Result<bool, RuntimeError> {
        let compare = compare.map(|value| self.array_index(value)).transpose()?;
        self.uses_text_comparison(compare)
    }

    fn uses_text_comparison(&self, compare: Option<i32>) -> Result<bool, RuntimeError> {
        match compare {
            None | Some(-1) => Ok(self.current_module().compare_text),
            Some(0) => Ok(false),
            Some(1) => Ok(true),
            _ => Err(self.fail(5, "Unsupported comparison mode")),
        }
    }

    fn find_string(
        &mut self,
        text: &str,
        needle: &str,
        text_compare: bool,
        locale: Option<&crate::collation::TextCollator>,
    ) -> Result<Option<std::ops::Range<usize>>, RuntimeError> {
        use unicode_segmentation::UnicodeSegmentation;
        if !text_compare || needle.is_empty() {
            return Ok(text.find(needle).map(|start| start..start + needle.len()));
        }
        let collator = locale.unwrap_or(&self.collator);
        let width = needle.graphemes(true).count();
        let boundaries = || {
            text.grapheme_indices(true)
                .map(|(byte, _)| byte)
                .chain(std::iter::once(text.len()))
        };
        for (start, end) in boundaries().zip(boundaries().skip(width)) {
            let cost = (end - start).max(needle.len()).div_ceil(16);
            self.remaining = self
                .remaining
                .checked_sub(cost)
                .ok_or_else(|| self.fail(28, "VBA string search limit exceeded"))?;
            if collator.compare(&text[start..end], needle).is_eq() {
                return Ok(Some(start..end));
            }
        }
        Ok(None)
    }

    fn string_search(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let reverse = matches!(intrinsic, Intrinsic::InStrRev);
        let bytes = matches!(intrinsic, Intrinsic::InStrB);
        let (text, needle, start, compare) = if reverse {
            let [text, needle, start, compare] = self.bind_intrinsic_arguments(
                arguments,
                &["stringcheck", "stringmatch", "start", "compare"],
            )?;
            (text, needle, start, compare.or(Some(Value::Integer(0))))
        } else {
            let [first, second, third, compare] =
                self.bind_intrinsic_arguments(arguments, &["arg1", "arg2", "arg3", "compare"])?;
            if third.is_some() {
                (second, third, first, compare)
            } else if compare.is_some() {
                return Err(self.fail(449, "InStr requires the start argument with Compare"));
            } else {
                (first, second, None, None)
            }
        };
        let (Some(text), Some(needle)) = (text, needle) else {
            return Err(self.fail(449, "Both search strings are required"));
        };
        let start = start
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(if reverse { -1 } else { 1 });
        let compare_code = compare.map(|value| self.array_index(value)).transpose()?;
        let locale = match compare_code {
            Some(lcid) if !reverse && lcid > 2 => Some(
                crate::collation::lcid_collator(lcid as u32)
                    .ok_or_else(|| self.fail(5, "Unsupported comparison locale"))?,
            ),
            _ => None,
        };
        let compare = locale.is_some() || self.uses_text_comparison(compare_code)?;
        if start < 1 && !(reverse && start == -1) {
            return Err(self.fail(5, "Invalid string search start"));
        }
        let text = self.scalar(text)?;
        let needle = self.scalar(needle)?;
        if text == Value::Null || needle == Value::Null {
            return Ok(Value::Null);
        }
        let text = self.coerce(text, &Type::String)?;
        let needle = self.coerce(needle, &Type::String)?;
        if !compare {
            return if bytes {
                Self::search_units(
                    &text.string_bytes(),
                    &needle.string_bytes(),
                    start,
                    false,
                    &mut self.remaining,
                    |window, needle| window == needle,
                )
            } else {
                Self::search_units(
                    &text.utf16(),
                    &needle.utf16(),
                    start,
                    reverse,
                    &mut self.remaining,
                    |window, needle| window == needle,
                )
            }
            .map(|position| Value::Long(position as i32))
            .map_err(|fault| self.fault(fault));
        }
        if (matches!(text, Value::Utf16(_)) || matches!(needle, Value::Utf16(_)))
            && !matches!(text, Value::ByteString(_))
            && !matches!(needle, Value::ByteString(_))
        {
            let text = text.utf16();
            let needle = needle.utf16();
            let size = if bytes { 2 } else { 1 };
            let length = text.len() * size;
            let start = if start == -1 { length } else { start as usize };
            if length == 0 || start > length {
                return Ok(Value::Long(0));
            }
            if needle.is_empty() {
                return Ok(Value::Long(start as i32));
            }
            let unit_start = (start - 1).div_ceil(size) + 1;
            let collator = locale.as_ref().unwrap_or(&self.collator);
            let found = Self::search_units(
                &text,
                &needle,
                unit_start as i32,
                reverse,
                &mut self.remaining,
                |window, needle| {
                    crate::collation::compare_utf16(window, needle, Some(collator)).is_eq()
                },
            )
            .map_err(|fault| self.fault(fault))?;
            return Ok(Value::Long(if found == 0 {
                0
            } else {
                ((found - 1) * size + 1) as i32
            }));
        }
        let (Value::Text(text), Value::Text(needle)) = (text, needle) else {
            return Err(self.fail(5, "This operation requires a well-formed UTF-16 string"));
        };
        let unit_size = if bytes { 2 } else { 1 };
        let length = text.encode_utf16().count() * unit_size;
        let start = if start == -1 { length } else { start as usize };
        if length == 0 || start > length {
            return Ok(Value::Long(0));
        }
        if needle.is_empty() {
            return Ok(Value::Long(start as i32));
        }
        let offset = if reverse {
            let end = utf16_boundary(&text, start).0;
            let text = &text[..end];
            let mut latest = None;
            let mut from = 0;
            use unicode_segmentation::UnicodeSegmentation;
            while let Some(found) = self.find_string(&text[from..], &needle, true, None)? {
                let start = from + found.start;
                latest = Some(start);
                from = start + text[start..].graphemes(true).next().unwrap().len();
            }
            latest
        } else {
            let (_, from) = utf16_boundary(&text, (start - 1).div_ceil(unit_size));
            self.find_string(&text[from..], &needle, true, locale.as_ref())?
                .map(|found| from + found.start)
        };
        Ok(Value::Long(offset.map_or(0, |offset| {
            (text[..offset].encode_utf16().count() * unit_size) as i32 + 1
        })))
    }

    fn search_units<T>(
        text: &[T],
        needle: &[T],
        start: i32,
        reverse: bool,
        remaining: &mut usize,
        matches: impl Fn(&[T], &[T]) -> bool,
    ) -> Result<usize, Fault> {
        let start = if start == -1 {
            text.len()
        } else {
            start as usize
        };
        if text.is_empty() || start > text.len() {
            return Ok(0);
        }
        if needle.is_empty() {
            return Ok(start);
        }
        let cost = needle.len().div_ceil(16);
        let mut windows = if reverse {
            text[..start].windows(needle.len()).enumerate()
        } else {
            text[start - 1..].windows(needle.len()).enumerate()
        };
        while let Some((position, window)) = if reverse {
            windows.next_back()
        } else {
            windows.next()
        } {
            *remaining = remaining
                .checked_sub(cost)
                .ok_or((28, "VBA string search limit exceeded"))?;
            if matches(window, needle) {
                return Ok(position + if reverse { 1 } else { start });
            }
        }
        Ok(0)
    }

    fn string_replace(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [text, needle, replacement, start, count, compare] = self.bind_intrinsic_arguments(
            arguments,
            &["expression", "find", "replace", "start", "count", "compare"],
        )?;
        let (Some(text), Some(needle), Some(replacement)) = (text, needle, replacement) else {
            return Err(self.fail(449, "Replace requires an expression, find and replacement"));
        };
        let text = self.string_value(text)?;
        let needle = self.string_value(needle)?;
        if matches!(needle, Value::ByteString(_)) {
            return Err(self.fail(
                5,
                "Replace search text must contain complete UTF-16 code units",
            ));
        }
        let replacement = self.string_value(replacement)?;
        let start = start
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(1);
        let count = count
            .map(|value| self.array_index(value))
            .transpose()?
            .unwrap_or(-1);
        let compare = self.string_compare_mode(compare)?;
        if start < 1 || count < -1 {
            return Err(self.fail(5, "Invalid Replace start or count"));
        }
        let start = start as usize - 1;
        let count = usize::try_from(count).unwrap_or(usize::MAX);
        if let (Value::Text(text), Value::Text(needle), Value::Text(replacement)) =
            (&text, &needle, &replacement)
        {
            let (before, after) = utf16_boundary(text, start);
            if before == after {
                return self.replace_text(&text[before..], needle, replacement, count, compare);
            }
        }
        self.replace_utf16(&text, &needle, &replacement, start, count, compare)
    }

    fn replace_text(
        &mut self,
        text: &str,
        needle: &str,
        replacement: &str,
        count: usize,
        compare: bool,
    ) -> Result<Value, RuntimeError> {
        if text.is_empty() || needle.is_empty() || count == 0 {
            return Ok(Value::Text(text.into()));
        }
        let mut output = String::new();
        let mut rest = 0;
        for _ in 0..count {
            let Some(found) = self.find_string(&text[rest..], needle, compare, None)? else {
                break;
            };
            self.tick()?;
            let prefix = &text[rest..rest + found.start];
            if output.len() + prefix.len() + replacement.len() > MAX_TEXT_BYTES {
                return Err(self.fail(14, "VBA string exceeds the execution limit"));
            }
            output.push_str(prefix);
            output.push_str(replacement);
            rest += found.end;
        }
        if output.len() + text.len() - rest > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        output.push_str(&text[rest..]);
        Ok(Value::Text(output))
    }

    fn replace_utf16(
        &mut self,
        text: &Value,
        needle: &Value,
        replacement: &Value,
        start: usize,
        count: usize,
        compare: bool,
    ) -> Result<Value, RuntimeError> {
        let units = text.utf16();
        if start >= units.len() {
            return Ok(Value::Text(String::new()));
        }
        let bytes = text.string_bytes();
        let needle = needle.utf16();
        if needle.is_empty() || count == 0 {
            return Ok(Value::from_string_bytes(bytes[start * 2..].to_vec()));
        }
        let replacement = replacement.string_bytes();
        let mut output = Vec::new();
        let mut rest = start;
        for _ in 0..count {
            let Some(found) = self.find_utf16(&units[rest..], &needle, compare)? else {
                break;
            };
            self.tick()?;
            let prefix = &bytes[rest * 2..(rest + found.start) * 2];
            if output.len() + prefix.len() + replacement.len() > MAX_TEXT_BYTES {
                return Err(self.fail(14, "VBA string exceeds the execution limit"));
            }
            output.extend_from_slice(prefix);
            output.extend_from_slice(&replacement);
            rest += found.end;
        }
        let tail = &bytes[rest * 2..];
        if output.len() + tail.len() > MAX_TEXT_BYTES {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        output.extend_from_slice(tail);
        Ok(Value::from_string_bytes(output))
    }

    fn filter_strings(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [Some(input), Some(needle), include, compare] = self
            .bind_intrinsic_arguments(arguments, &["sourcearray", "match", "include", "compare"])?
        else {
            return Err(self.fail(449, "Filter requires a source array and a search string"));
        };
        let Value::Array(array) = input else {
            return Err(self.fail(13, "Filter requires a one-dimensional array"));
        };
        if array.bounds.len() != 1 {
            return Err(self.fail(5, "Filter requires an allocated one-dimensional array"));
        }
        let needle = self.string_argument(needle)?;
        let include = self.scalar(include.unwrap_or(Value::Boolean(true)))?;
        let Value::Boolean(include) = self.coerce(include, &Type::Boolean)? else {
            unreachable!();
        };
        let compare = self.string_compare_mode(compare)?;
        let mut matches = Vec::new();
        let mut bytes = 0;
        for item in array.iter() {
            self.tick()?;
            let text = self.string_argument(item)?;
            let found = self.find_string(&text, &needle, compare, None)?.is_some();
            if found == include {
                bytes += text.len();
                if bytes > MAX_TEXT_BYTES {
                    return Err(self.fail(14, "VBA string array exceeds the execution limit"));
                }
                matches.push(Value::Text(text));
            }
        }
        Ok(Value::Array(Box::new(crate::VbaArray::from_typed_values(
            Type::String,
            0,
            matches,
        ))))
    }

    fn string_array(
        &mut self,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let split = matches!(intrinsic, Intrinsic::Split);
        let [input, delimiter, limit, compare] = if split {
            self.bind_intrinsic_arguments(
                arguments,
                &["expression", "delimiter", "limit", "compare"],
            )?
        } else {
            let [array, delimiter] =
                self.bind_intrinsic_arguments(arguments, &["sourcearray", "delimiter"])?;
            [array, delimiter, None, None]
        };
        let input = input.ok_or_else(|| self.fail(449, "Required argument is missing"))?;
        let delimiter = delimiter.unwrap_or_else(|| Value::Text(" ".into()));
        if split {
            let delimiter = self.string_value(delimiter)?;
            if matches!(delimiter, Value::ByteString(_)) {
                return Err(self.fail(5, "Split delimiter must contain complete UTF-16 code units"));
            }
            let text = self.string_value(input)?;
            let limit = limit
                .map(|value| self.array_index(value))
                .transpose()?
                .unwrap_or(-1);
            let compare = self.string_compare_mode(compare)?;
            if limit < -1 {
                return Err(self.fail(5, "Invalid Split limit"));
            }
            let limit = usize::try_from(limit).unwrap_or(usize::MAX);
            let parts = match (text, delimiter) {
                (Value::Text(text), Value::Text(delimiter)) => {
                    let mut parts = Vec::new();
                    if !text.is_empty() && limit != 0 {
                        let mut rest = text.as_str();
                        if !delimiter.is_empty() {
                            for _ in 1..limit {
                                let Some(found) =
                                    self.find_string(rest, &delimiter, compare, None)?
                                else {
                                    break;
                                };
                                self.tick()?;
                                parts.push(Value::Text(rest[..found.start].into()));
                                rest = &rest[found.end..];
                            }
                        }
                        parts.push(Value::Text(rest.into()));
                    }
                    parts
                }
                (text, delimiter) => self.split_utf16(&text, &delimiter, limit, compare)?,
            };
            return Ok(Value::Array(Box::new(crate::VbaArray::from_typed_values(
                Type::String,
                0,
                parts,
            ))));
        }
        let delimiter = self.string_value(delimiter)?;
        let Value::Array(array) = input else {
            return Err(self.fail(13, "Join requires a one-dimensional array"));
        };
        if array.bounds.len() != 1 {
            return Err(self.fail(5, "Join requires an allocated one-dimensional array"));
        }
        let empty = Value::Text(String::new());
        let mut output = String::new();
        let mut raw_output = None;
        for (position, value) in array.iter().enumerate() {
            self.tick()?;
            let item = self.string_value(value)?;
            let separator = if position == 0 { &empty } else { &delimiter };
            if let (None, Value::Text(separator), Value::Text(item)) =
                (&raw_output, separator, &item)
            {
                if output
                    .len()
                    .saturating_add(separator.len())
                    .saturating_add(item.len())
                    > MAX_TEXT_BYTES
                {
                    return Err(self.fail(14, "VBA string exceeds the execution limit"));
                }
                output.push_str(separator);
                output.push_str(item);
            } else {
                let output = raw_output.get_or_insert_with(|| {
                    std::mem::take(&mut output)
                        .encode_utf16()
                        .flat_map(u16::to_le_bytes)
                        .collect::<Vec<_>>()
                });
                let separator = separator.string_bytes();
                let item = item.string_bytes();
                if output
                    .len()
                    .saturating_add(separator.len())
                    .saturating_add(item.len())
                    > MAX_TEXT_BYTES
                {
                    return Err(self.fail(14, "VBA string exceeds the execution limit"));
                }
                output.extend_from_slice(&separator);
                output.extend_from_slice(&item);
            }
        }
        Ok(raw_output.map_or(Value::Text(output), Value::from_string_bytes))
    }

    fn split_utf16(
        &mut self,
        text: &Value,
        delimiter: &Value,
        limit: usize,
        compare: bool,
    ) -> Result<Vec<Value>, RuntimeError> {
        let bytes = text.string_bytes();
        if bytes.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let units = text.utf16();
        let delimiter = delimiter.utf16();
        let mut parts = Vec::new();
        let mut offset = 0;
        if !delimiter.is_empty() {
            for _ in 1..limit {
                let Some(found) = self.find_utf16(&units[offset..], &delimiter, compare)? else {
                    break;
                };
                self.tick()?;
                let start = offset + found.start;
                parts.push(Value::from_string_bytes(
                    bytes[offset * 2..start * 2].to_vec(),
                ));
                offset += found.end;
            }
        }
        // Copy the original final bytes so an odd tail cannot be dropped by UTF-16 decoding.
        parts.push(Value::from_string_bytes(bytes[offset * 2..].to_vec()));
        Ok(parts)
    }

    fn find_utf16(
        &mut self,
        text: &[u16],
        needle: &[u16],
        compare: bool,
    ) -> Result<Option<std::ops::Range<usize>>, RuntimeError> {
        let collator = compare.then_some(&self.collator);
        let found = Self::search_units(
            text,
            needle,
            1,
            false,
            &mut self.remaining,
            |window, needle| crate::collation::compare_utf16(window, needle, collator).is_eq(),
        )
        .map_err(|fault| self.fault(fault))?;
        Ok(found
            .checked_sub(1)
            .map(|start| start..start + needle.len()))
    }

    fn string_value(&mut self, value: Value) -> Result<Value, RuntimeError> {
        self.scalar(value)?
            .convert(&Type::String)
            .map_err(|fault| self.fault(fault))
    }

    fn string_argument(&mut self, value: Value) -> Result<String, RuntimeError> {
        let Value::Text(text) = self.string_value(value)? else {
            return Err(self.fail(5, "This operation requires a well-formed UTF-16 string"));
        };
        Ok(text)
    }

    fn string_length(&mut self, argument: Argument, bytes: bool) -> Result<Value, RuntimeError> {
        if let Some(kind) = argument.declared_type() {
            let size = match kind {
                Type::Byte => Some(1),
                Type::Boolean | Type::Integer => Some(2),
                Type::Long | Type::Single => Some(4),
                Type::Double | Type::LongLong | Type::Currency | Type::Date => Some(8),
                _ => None,
            };
            if let Some(size) = size {
                return Ok(Value::Long(size));
            }
        }
        let value = self.read_argument(argument)?;
        if matches!(value, Value::Record(_)) {
            return self.record_length(value, bytes);
        }
        let value = self.scalar(value)?;
        if value == Value::Null {
            return Ok(Value::Null);
        }
        let value = self.coerce(value, &Type::String)?;
        let length = if bytes {
            value.string_byte_len()
        } else {
            value.utf16().len()
        };
        i32::try_from(length)
            .map(Value::Long)
            .map_err(|_| self.fail(6, "Overflow"))
    }

    fn substring(
        &mut self,
        name: &str,
        intrinsic: Intrinsic,
        arguments: Vec<Argument>,
    ) -> Result<Value, RuntimeError> {
        let (value, quantity, length) = if matches!(intrinsic, Intrinsic::Mid) {
            let [value, start, length] =
                self.bind_intrinsic_arguments(arguments, &["string", "start", "length"])?;
            (value, start, length)
        } else {
            let [value, length] =
                self.bind_intrinsic_arguments(arguments, &["string", "length"])?;
            (value, length, None)
        };
        let (Some(value), Some(quantity)) = (value, quantity) else {
            return Err(self.fail(449, format!("Required argument omitted in {name}")));
        };
        let value = self.scalar(value)?;
        if value == Value::Null {
            return self.null_string_result(name);
        }
        let value = self.coerce(value, &Type::String)?;
        let quantity = self.substring_quantity(quantity)?;
        let length = if matches!(intrinsic, Intrinsic::Mid) {
            length
                .map(|value| self.substring_quantity(value))
                .transpose()?
                .unwrap_or(usize::MAX)
        } else {
            quantity
        };
        let full_range = |size: usize| {
            let start = match intrinsic {
                Intrinsic::Left => 0,
                Intrinsic::Right => size.saturating_sub(quantity),
                Intrinsic::Mid => quantity
                    .checked_sub(1)
                    .ok_or_else(|| self.fail(5, "Invalid procedure call or argument"))?
                    .min(size),
                _ => unreachable!(),
            };
            let end = start.saturating_add(length).min(size);
            Ok(start..end)
        };
        if name.trim_end_matches('$').ends_with('b') {
            let bytes = value.string_bytes();
            Ok(Value::from_string_bytes(
                bytes[full_range(bytes.len())?].to_vec(),
            ))
        } else {
            let units = value.utf16();
            Ok(Value::from_utf16(units[full_range(units.len())?].to_vec()))
        }
    }

    fn substring_quantity(&mut self, value: Value) -> Result<usize, RuntimeError> {
        let value = self
            .scalar(value)?
            .convert(&Type::Long)
            .map_err(|fault| self.fault(fault))?;
        let Value::Long(value) = value else {
            unreachable!()
        };
        usize::try_from(value).map_err(|_| self.fail(5, "Invalid procedure call or argument"))
    }

    fn null_string_result(&self, name: &str) -> Result<Value, RuntimeError> {
        if name.ends_with('$') {
            Err(self.fail(94, "Invalid use of Null"))
        } else {
            Ok(Value::Null)
        }
    }

    fn current_project_form(&self) -> Option<u64> {
        self.current.as_ref().filter(|form| form.0.form_state.is_some())
            .map(|form| form.0.form_load_order.get())
    }

    fn evaluate_name(&mut self, scope: &Slots, name: &str) -> Result<Value, RuntimeError> {
        let value = {
            if let Some(slot) = self.variable(scope, name)? {
                self.read_slot(&slot)?
            } else if let Some(value) =
                crate::syntax::enum_member(&self.current_module().enums, name)
            {
                value.clone()
            } else {
                match name {
                    "true" => Value::Boolean(true),
                    "false" => Value::Boolean(false),
                    "empty" => Value::Empty,
                    "null" => Value::Null,
                    "nothing" => Value::Nothing,
                    "err" => self.err_object()?,
                    "me" => {
                        if let Some(instance) = self.current.clone() {
                            Value::Instance(instance)
                        } else {
                            self.host
                                .global("me", &[])
                                .map_err(|error| self.host_error(error))?
                                .ok_or_else(|| {
                                    self.fail(424, "Me is only available in an object module")
                                })?
                        }
                    }
                    _ if self.current_module().procedures.iter().any(|procedure| {
                        simple_procedure_matches(procedure, name, false)
                    }) || self.project_procedure(name, false)?.is_some() =>
                    {
                        self.call(name, Vec::new(), false)?
                    }
                    _ if let Some(value) = self.project_enum_member(name)? => value.clone(),
                    "userforms" => self.user_forms_object()?,
                    "error" | "error$" => self.error_text(Vec::new())?,
                    "date" => self.clock_value(ClockFunction::Date)?,
                    "date$" => self.clock_value(ClockFunction::DateText)?,
                    "time" => self.clock_value(ClockFunction::Time)?,
                    "time$" => self.clock_value(ClockFunction::TimeText)?,
                    "now" => self.clock_value(ClockFunction::Now)?,
                    "timer" => self.clock_value(ClockFunction::Timer)?,
                    "rnd" => self.random_value(1.),
                    "freefile" => self.free_file(Vec::new())?,
                    "command" | "command$" => {
                        self.intrinsic(name, Intrinsic::Command, Vec::new())?
                    }
                    "calendar" => self.calendar_value(&[])?,
                    _ if let Some(constant) = crate::value::builtin_constant(name) => constant,
                    "erl" => self.error_line(),
                    _ => {
                        let design = if let Some(identity) = self.current_project_form() {
                            self.host.project_form_member(identity, name, &[])
                                .map_err(|error| self.host_error(error))?
                        } else {
                            None
                        };
                        let root = if design.is_some() {
                            design
                        } else {
                            self.host.global(name, &[]).map_err(|error| self.host_error(error))?
                        };
                        if let Some(root) = root {
                            root
                        } else if self.current_module().explicit {
                            return Err(self.fail(35, format!("Variable not defined: {name}")));
                        } else {
                            Value::default_for(&self.current_module().default_types.for_name(name))
                        }
                    }
                }
            }
        };
        Ok(value)
    }

    fn evaluate(
        &mut self,
        scope: &mut Slots,
        expression: &Expression,
    ) -> Result<Value, RuntimeError> {
        self.evaluate_expression(scope, expression, None)
    }

    fn evaluate_expression(
        &mut self,
        scope: &mut Slots,
        expression: &Expression,
        // An exceptional Double value travels straight to the Let target
        // before this fault is raised. Enclosing operators cannot consume it.
        assignment_fault: Option<&mut Option<Fault>>,
    ) -> Result<Value, RuntimeError> {
        self.tick()?;
        match expression {
            Expression::Call(name, arguments) => self.evaluate_call(scope, name, arguments),
            Expression::Binary(operator, left, right) => {
                self.evaluate_binary(scope, *operator, left, right, assignment_fault)
            }
            _ => self.evaluate_noncall_expression(scope, expression, assignment_fault),
        }
    }

    fn evaluate_call(
        &mut self,
        scope: &mut Slots,
        name: &str,
        expressions: &[Expression],
    ) -> Result<Value, RuntimeError> {
        if let Some(slot) = self.array_slot(scope, name)? {
            if expressions.is_empty() {
                return Ok(slot.borrow().read());
            }
            let indexes = self.array_indexes(scope, expressions)?;
            return self.read_array_index(&slot, &indexes);
        }
        let receiver = self.indexed_object_variable(scope, name)?;
        let value = match receiver {
            Some(Value::Instance(instance)) => {
                let arguments = self.arguments(scope, expressions)?;
                self.read_class_default(instance, arguments)?
            }
            Some(Value::Object(handle)) => {
                let plan = self.plan_host_arguments(handle, "item", expressions)?;
                let arguments = self.evaluate_host_arguments(scope, plan)?;
                self.host
                    .default_member(handle, &arguments)
                    .map_err(|error| self.host_error(error))?
                    .ok_or_else(|| {
                        self.fail(438, format!("Object {name} has no indexed default member"))
                    })?
            }
            Some(Value::Nothing) => {
                return Err(self.fail(91, "Object variable not set"));
            }
            None if self
                .indexable_procedure_result(name, expressions.len())?
                .is_some() =>
            {
                let receiver = self.call(name, Vec::new(), expressions.len() == 2)?;
                self.read_indexed_value(scope, receiver, expressions)?
            }
            _ => {
                let arguments = self.arguments(scope, expressions)?;
                self.call(name, arguments, expressions.len() == 2)?
            }
        };
        self.bounded_expression_value(value)
    }

    fn evaluate_noncall_expression(
        &mut self,
        scope: &mut Slots,
        expression: &Expression,
        mut assignment_fault: Option<&mut Option<Fault>>,
    ) -> Result<Value, RuntimeError> {
        let value = match expression {
            Expression::Date(serial) => Value::Date(*serial),
            Expression::Number(text) => literal(text).map_err(|f| self.fault(f))?,
            Expression::Text(text) => Value::Text(text.clone()),
            Expression::Omitted => Value::Missing,
            Expression::NamedArgument(name, _) => {
                return Err(self.fail(448, format!("Named argument not found: {name}")));
            }
            Expression::New(name) => self.new_instance(name)?,
            Expression::WithObject => self
                .with_objects
                .last()
                .map(|receiver| receiver.record.as_ref().map_or_else(|| receiver.value.clone(), |binding| binding.slot.borrow().read()))
                .ok_or_else(|| self.fail(424, "Object required"))?,
            Expression::Name(name) => self.evaluate_name(scope, name)?,
            Expression::Index(object, expressions) => {
                let receiver = self.evaluate(scope, object)?;
                self.read_indexed_value(scope, receiver, expressions)?
            }
            Expression::Call(..) => unreachable!(),
            Expression::Member { object, name, arguments }
                if name == "err" && arguments.is_empty() && self.is_vba_library_root(scope, object)? =>
            {
                self.err_object()?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if matches!(object.as_ref(), Expression::Name(enum_name)
                    if self.variable(scope, enum_name)?.is_none() && self.current_module().enums.contains_key(enum_name)) =>
            {
                let Expression::Name(enum_name) = object.as_ref() else {
                    unreachable!()
                };
                if !arguments.is_empty() {
                    return Err(self.fail(450, "An enumeration member does not take arguments"));
                }
                self.current_module().enums[enum_name]
                    .get(name)
                    .cloned()
                    .ok_or_else(|| {
                        self.fail(35, format!("Unknown enumeration member {enum_name}.{name}"))
                    })?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if self.project_module_index(scope, object, name).is_some() => {
                self.call_qualified_project(scope, object, name, arguments)?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if let Expression::Name(enum_name) = object.as_ref()
                && self.variable(scope, enum_name)?.is_none()
                && let Some(members) = self.project_enum(enum_name)? =>
            {
                if !arguments.is_empty() {
                    return Err(self.fail(450, "An enumeration member does not take arguments"));
                }
                members.get(name).cloned().ok_or_else(|| {
                    self.fail(35, format!("Unknown enumeration member {enum_name}.{name}"))
                })?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if matches!(object.as_ref(), Expression::Name(library) if library == "vba")
                && self.variable(scope, "vba")?.is_none() =>
            {
                if name == "calendar" {
                    return self.calendar_value(arguments);
                }
                if arguments.is_empty()
                    && let Some(constant) = crate::value::builtin_constant(name)
                {
                    return Ok(constant);
                }
                let intrinsic = Intrinsic::resolve(name)
                    .ok_or_else(|| self.fail(35, format!("Unknown VBA library member {name}")))?;
                let arguments = self.arguments(scope, arguments)?;
                let qualified = if matches!(intrinsic, Intrinsic::Array) {
                    "vba.array"
                } else {
                    name
                };
                self.intrinsic(qualified, intrinsic, arguments)?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } if matches!(object.as_ref(), Expression::Name(name) if name == "err")
                && self.variable(scope, "err")?.is_none() =>
            {
                if name == "raise" {
                    let arguments = self.raise_arguments(scope, arguments)?;
                    return Err(self.raise_error(&arguments)?);
                }
                if !arguments.is_empty() {
                    return Err(self.fail(450, format!("Wrong argument count for Err.{name}")));
                }
                self.read_err_member(name)?
            }
            Expression::Member {
                object,
                name,
                arguments,
            } => {
                let argument = self.object_member_argument(scope, object, name, arguments)?;
                self.read_argument(argument)?
            }
            Expression::Group(value) => self.evaluate_expression(scope, value, assignment_fault)?,
            Expression::TypeOf(object, kind) => {
                if let Type::Class(class) = kind
                    && !self.sessions[self.active].classes.contains_key(class)
                    && !self.sessions[self.active].automation.contains_key(class)
                    && !self.sessions[self.active].module.designer_types.contains(class)
                    && crate::syntax::host_type(class).is_none()
                {
                    return Err(self.fail(35, format!("Unknown VBA class {class}")));
                }
                let object = self.evaluate(scope, object)?;
                let matches = match (object, kind) {
                    (Value::Nothing, _) => return Err(self.fail(91, "Object variable not set")),
                    (Value::Instance(object), kind) => {
                        self.instance_session(&object)?;
                        kind == &Type::Object
                            || matches!(kind, Type::Class(class) if object.supports_interface(class) || self.portable_automation_supports_type(&object, class))
                    }
                    (Value::Object(object), Type::Class(class)) => {
                        self.host_object_supports_type(object, class)
                    }
                    (Value::Object(_), Type::Object) => true,
                    (Value::Record(record), Type::Record(expected)) => record.layout == *expected,
                    _ => false,
                };
                Value::Boolean(matches)
            }
            Expression::Unary(operator, operand) => {
                let variant = self.scalar_expression_is_variant(scope, operand);
                let value =
                    self.evaluate_expression(scope, operand, assignment_fault.as_deref_mut())?;
                if assignment_fault
                    .as_ref()
                    .is_some_and(|fault| fault.is_some())
                {
                    return Ok(value);
                }
                let value = self.scalar(value)?;
                self.regional
                    .unary(*operator, value, variant)
                    .map_err(|f| self.fault(f))?
            }
            Expression::Binary(..) => unreachable!(),
        };
        self.bounded_expression_value(value)
    }

    fn evaluate_binary(
        &mut self,
        scope: &mut Slots,
        operator: Binary,
        left: &Expression,
        right: &Expression,
        mut assignment_fault: Option<&mut Option<Fault>>,
    ) -> Result<Value, RuntimeError> {
        let value = if matches!(operator, Binary::Is) {
            let left = self.evaluate(scope, left)?;
            let right = self.evaluate(scope, right)?;
            if !left.is_object() || !right.is_object() {
                return Err(self.fail(424, "The Is operator requires object references"));
            }
            Value::Boolean(left == right)
        } else {
            let double_assignment = assignment_fault.is_some()
                && matches!(operator, Binary::Divide | Binary::Multiply)
                && self.scalar_declared_type(scope, left) == Some(Type::Double)
                && self.scalar_declared_type(scope, right) == Some(Type::Double);
            let variants = [
                self.scalar_expression_is_variant(scope, left),
                self.scalar_expression_is_variant(scope, right),
            ];
            let left = self.evaluate_expression(scope, left, assignment_fault.as_deref_mut())?;
            if assignment_fault
                .as_ref()
                .is_some_and(|fault| fault.is_some())
            {
                return Ok(left);
            }
            let left = self.scalar(left)?;
            let right = self.evaluate_expression(scope, right, assignment_fault.as_deref_mut())?;
            if assignment_fault
                .as_ref()
                .is_some_and(|fault| fault.is_some())
            {
                return Ok(right);
            }
            let right = self.scalar(right)?;
            if double_assignment
                && let Some(pending_fault) = assignment_fault
                && let Some((value, fault)) = double_assignment_fault(operator, &left, &right)
            {
                *pending_fault = Some(fault);
                value
            } else {
                self.binary_operation(operator, left, right, variants)?
            }
        };
        self.bounded_expression_value(value)
    }

    fn bounded_expression_value(&self, value: Value) -> Result<Value, RuntimeError> {
        if matches!(&value, Value::Text(text) if text.len() > MAX_TEXT_BYTES) {
            return Err(self.fail(14, "VBA string exceeds the execution limit"));
        }
        Ok(value)
    }

    fn binary_operation(
        &self,
        operator: Binary,
        left: Value,
        right: Value,
        variants: [bool; 2],
    ) -> Result<Value, RuntimeError> {
        let (left, right) = self
            .regional
            .prepare_binary_with_date(operator, left, right, variants, || self.local_date())
            .map_err(|fault| self.fault(fault))?;
        left.binary_with_variant(operator, right, variants, self.module_collator())
            .map_err(|fault| self.fault(fault))
    }

    fn variant_expression(&self, scope: &Slots, expression: &Expression) -> bool {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        match expression {
            Expression::Name(name) => {
                if let Some(binding) = self.variable_binding(scope, name).ok().flatten() {
                    return binding.declared_kind() == Type::Variant;
                }
                matches!(name.as_str(), "empty" | "null")
                    || self
                        .procedure_returns_variant(name, false)
                        .unwrap_or_else(|| {
                            Intrinsic::bare_declared_result(name) == Some(Type::Variant)
                        })
            }
            Expression::Call(name, arguments) => {
                if let Some(binding) = self.variable_binding(scope, name).ok().flatten() {
                    return self
                        .indexed_declared_type(binding.declared_kind(), !arguments.is_empty())
                        == Type::Variant;
                }
                if let Some(result) = self.procedure_returns_variant(name, arguments.len() == 2) {
                    return result;
                }
                Intrinsic::declared_result(name) == Some(Type::Variant)
            }
            Expression::Member { .. } | Expression::Index(..) => {
                self.declared_type(scope, expression) == Some(Type::Variant)
            }
            Expression::Group(inner) => self.variant_expression(scope, inner),
            Expression::Unary(_, inner) => self.scalar_expression_is_variant(scope, inner),
            Expression::Binary(Binary::Is, ..) => false,
            Expression::Binary(_, left, right) => {
                self.scalar_expression_is_variant(scope, left)
                    || self.scalar_expression_is_variant(scope, right)
            }
            _ => false,
        }
    }

    fn scalar_expression_is_variant(&self, scope: &Slots, expression: &Expression) -> bool {
        self.scalar_declared_type(scope, expression) == Some(Type::Variant)
            || self.variant_expression(scope, expression)
    }

    fn scalar_declared_type(&self, scope: &Slots, expression: &Expression) -> Option<Type> {
        let mut kind = self.declared_type(scope, expression)?;
        for _ in 0..MAX_CALL_DEPTH {
            let Type::Class(class) = kind else {
                return Some(if kind == Type::Object {
                    Type::Variant
                } else {
                    kind
                });
            };
            let Some(class_module) = self.sessions[self.active].classes.get(&class) else {
                // Host objects use their Value member when evaluated as a scalar.
                return self
                    .host
                    .member_returns_variant(&class, "value")
                    .then_some(Type::Variant);
            };
            let getter = class_module.module.code.default_getter()?;
            if getter
                .parameters
                .iter()
                .any(|parameter| parameter.default.is_none())
            {
                return None;
            }
            kind = getter.returns.clone()?;
        }
        None
    }

    fn procedure_returns_variant(&self, name: &str, two_index_arguments: bool) -> Option<bool> {
        self.procedure_return_type(name, two_index_arguments)
            .map(|kind| kind == Type::Variant)
    }

    fn procedure_return_type(&self, name: &str, two_index_arguments: bool) -> Option<Type> {
        let procedure = self
            .simple_procedure(name, two_index_arguments)
            .ok()
            .flatten()?;
        procedure
            .returns
            .clone()
            .filter(|_| procedure.matches_name(name))
    }

    fn simple_procedure(
        &self,
        name: &str,
        two_index_arguments: bool,
    ) -> Result<Option<&Procedure>, RuntimeError> {
        let matches = |procedure| simple_procedure_matches(procedure, name, two_index_arguments);
        if let Some(procedure) = self
            .current_module()
            .procedures
            .iter()
            .find(|proc| matches(proc))
        {
            return Ok(Some(procedure));
        }
        Ok(self
            .project_procedure(name, two_index_arguments)?
            .and_then(|module| {
                self.sessions[module]
                    .module
                    .code
                    .procedures
                    .iter()
                    .find(|proc| !proc.private && matches(proc))
            }))
    }

    fn indexable_procedure_result(
        &self,
        name: &str,
        indices: usize,
    ) -> Result<Option<Type>, RuntimeError> {
        if indices == 0 {
            return Ok(None);
        }
        Ok(self
            .simple_procedure(name, indices == 2)?
            .filter(|procedure| procedure.matches_name(name) && returns_indexable_value(procedure))
            .and_then(|procedure| procedure.returns.clone()))
    }

    fn indexed_declared_type(&self, kind: Type, indexed: bool) -> Type {
        match kind {
            Type::Array(element, _) if indexed => *element,
            Type::Object if indexed => Type::Variant,
            Type::Class(class) if indexed => {
                let result = match self.sessions[self.active].classes.get(&class) {
                    Some(declaration) => declaration
                        .module
                        .code
                        .default_getter()
                        .and_then(|getter| getter.returns.clone()),
                    None if class == "collection" || self.host.member_returns_variant(&class, "item") => {
                        Some(Type::Variant)
                    }
                    None => self
                        .host
                        .object_result_class(Some(&class), "item", true)
                        .map(Type::host_object),
                };
                result.unwrap_or(Type::Class(class))
            }
            kind => kind,
        }
    }

    fn declared_type(&self, scope: &Slots, expression: &Expression) -> Option<Type> {
        // limit-ok: expression tree depth capped at 64 in syntax::expression
        match expression {
            Expression::Number(text) => Some(match literal(text).ok()? {
                Value::Byte(_) => Type::Byte,
                Value::Integer(_) => Type::Integer,
                Value::Long(_) => Type::Long,
                Value::LongLong(_) => Type::LongLong,
                Value::Single(_) => Type::Single,
                Value::Double(_) => Type::Double,
                Value::Currency(_) => Type::Currency,
                _ => return None,
            }),
            Expression::Date(_) => Some(Type::Date),
            Expression::Text(_) => Some(Type::String),
            Expression::Name(name) if name == "me" => self
                .current
                .as_ref()
                .map(|instance| Type::Class(instance.class_name().into()))
                .or_else(|| self.host.object_result_class(None, "me", false).map(Type::host_object)),
            Expression::Name(name) | Expression::Call(name, _) => {
                let indexed =
                    matches!(expression, Expression::Call(_, arguments) if !arguments.is_empty());
                if let Some(binding) = self.variable_binding(scope, name).ok().flatten() {
                    return Some(self.indexed_declared_type(binding.declared_kind(), indexed));
                }
                if let Expression::Call(_, arguments) = expression
                    && let Some(result) = self
                        .indexable_procedure_result(name, arguments.len())
                        .ok()
                        .flatten()
                {
                    return Some(self.indexed_declared_type(result, true));
                }
                let two_index_arguments =
                    matches!(expression, Expression::Call(_, arguments) if arguments.len() == 2);
                self.procedure_return_type(name, two_index_arguments)
                    .or_else(|| {
                        let intrinsic = if matches!(expression, Expression::Call(..)) {
                            Intrinsic::declared_result(name)
                        } else {
                            Intrinsic::bare_declared_result(name)
                        };
                        intrinsic.or_else(|| {
                            self.host
                                .object_result_class(None, name, indexed)
                                .map(Type::host_object)
                        })
                    })
            }
            Expression::New(class) => Some(Type::Class(class.clone())),
            Expression::WithObject => self
                .with_objects
                .last()
                .and_then(|receiver| receiver.declared_type.clone()),
            Expression::Group(inner) => self.declared_type(scope, inner),
            Expression::Unary(
                crate::syntax::Unary::Keep | crate::syntax::Unary::Negate,
                operand,
            ) => {
                let operand = self.scalar_declared_type(scope, operand)?;
                Some(match operand {
                    Type::String | Type::FixedString(_) => Type::Double,
                    Type::Boolean => Type::Integer,
                    operand => operand,
                })
            }
            Expression::Binary(Binary::Is, ..) | Expression::TypeOf(..) => Some(Type::Boolean),
            Expression::Binary(operator, left, right) => binary_arithmetic_declared_type(
                *operator,
                self.scalar_declared_type(scope, left)?,
                self.scalar_declared_type(scope, right)?,
            ),
            Expression::Index(object, _) => self
                .declared_type(scope, object)
                .map(|kind| self.indexed_declared_type(kind, true)),
            Expression::Member {
                object,
                name,
                arguments,
            } => {
                if let Some(index) = self.project_module_index(scope, object, name) {
                    if let Some(slot) = self.project_field(index, name) {
                        return Some(self.indexed_declared_type(
                            slot.borrow().kind.clone(),
                            !arguments.is_empty(),
                        ));
                    }
                    let procedure = self.project_readable_procedure(index, name)?;
                    return self.member_result_type(procedure, !arguments.is_empty());
                }
                if let Some(module) = self.vba_standard_module(scope, object).ok()? {
                    if module == VbaModule::DateTime && name == "calendar" && arguments.is_empty() {
                        return Some(Type::Integer);
                    }
                    module.intrinsic(name)?;
                    return Intrinsic::declared_result(name);
                }
                if matches!(object.as_ref(), Expression::Name(library) if library == "vba")
                    && self.variable(scope, "vba").ok()?.is_none()
                    && !self.current_module().enums.contains_key("vba")
                    && self.project_enum("vba").ok()?.is_none()
                {
                    if name == "calendar" && arguments.is_empty() {
                        return Some(Type::Integer);
                    }
                    return Intrinsic::declared_result(name);
                }
                self.declared_member_type(scope, object, name, !arguments.is_empty())
            }
            _ => None,
        }
    }

    fn declared_member_type(
        &self,
        scope: &Slots,
        object: &Expression,
        name: &str,
        indexed: bool,
    ) -> Option<Type> {
        match self.declared_type(scope, object)? {
            Type::Record(record) => record.field(name).map(|(_, kind)| self.indexed_declared_type(kind.clone(), indexed)),
            Type::Class(class) => {
                let Some(module) = self.sessions[self.active]
                    .classes
                    .get(&class)
                    .map(|class| &class.module.code)
                else {
                    if class == "collection" {
                        return match name {
                            "item" => Some(Type::Variant),
                            "count" => Some(Type::Long),
                            _ => None,
                        };
                    }
                    if let Some(kind) = self
                        .host
                        .member_result_vartype(&class, name)
                        .and_then(Type::from_automation_code)
                    {
                        return Some(kind);
                    }
                    return self
                        .host
                        .object_result_class(Some(&class), name, indexed)
                        .map(Type::host_object);
                };
                if let Some(procedure) = module
                    .procedures
                    .iter()
                    .find(|procedure| procedure.matches_name(name) && readable_procedure(procedure))
                {
                    return self.member_result_type(procedure, indexed);
                }
                let (base, kind) = Type::identifier_suffix(name);
                module
                    .declarations
                    .iter()
                    .find(|field| {
                        field.name == base
                            && kind
                                .as_ref()
                                .is_none_or(|kind| field.kind.matches_identifier_suffix(kind))
                    })
                    .map(|field| self.indexed_declared_type(field.kind.clone(), indexed))
            }
            Type::Object | Type::Variant => Some(Type::Variant),
            _ => None,
        }
    }

    fn project_readable_procedure(&self, index: usize, name: &str) -> Option<&Procedure> {
        self.sessions[index]
            .module
            .code
            .procedures
            .iter()
            .find(|procedure| {
                procedure.matches_name(name)
                    && readable_procedure(procedure)
                    && (!procedure.private || self.current.is_none() && index == self.active)
            })
    }

    fn member_result_type(&self, procedure: &Procedure, indexed: bool) -> Option<Type> {
        let kind = procedure.returns.clone()?;
        Some(self.indexed_declared_type(kind, indexed && returns_indexable_value(procedure)))
    }

    fn condition(
        &mut self,
        scope: &mut Slots,
        expression: &Expression,
    ) -> Result<bool, RuntimeError> {
        let value = self.evaluate(scope, expression)?;
        self.condition_value(value)
    }

    fn condition_value(&mut self, value: Value) -> Result<bool, RuntimeError> {
        let value = self.scalar(value)?;
        if value == Value::Null {
            Ok(false)
        } else {
            self.regional
                .boolean(value)
                .map_err(|fault| self.fault(fault))
        }
    }

    fn err_object(&mut self) -> Result<Value, RuntimeError> {
        if let Some(instance) = self.sessions[0].err_object.clone() {
            return Ok(Value::Instance(instance));
        }
        let active = std::mem::replace(&mut self.active, 0);
        let result = self.initialize_instance(
            "errobject",
            Rc::from("ErrObject"),
            Self::builtin_instance_module(),
            Some(BuiltinObject::ErrObject),
        );
        self.active = active;
        if let Ok(Value::Instance(instance)) = &result {
            self.sessions[0].err_object = Some(instance.clone());
        }
        result
    }

    fn read_err_member(&mut self, name: &str) -> Result<Value, RuntimeError> {
        Ok(match name {
            "number" => self.error_number(),
            "description" => Value::Text(
                self.last_error
                    .as_ref()
                    .map_or_else(String::new, |error| error.message.clone()),
            ),
            "source" => Value::Text(
                self.raised_error()
                    .map_or("", |error| error.source.as_str())
                    .into(),
            ),
            "helpfile" => Value::Text(
                self.raised_error()
                    .map_or("", |error| error.help_file.as_str())
                    .into(),
            ),
            "lastdllerror" => Value::Long(self.last_dll_error),
            "helpcontext" => Value::Long(self.raised_error().map_or(0, |error| error.help_context)),
            "clear" => {
                self.last_error = None;
                Value::Empty
            }
            _ => return Err(self.fail(438, format!("Unknown Err member {name}"))),
        })
    }

    fn error_number(&self) -> Value {
        Value::Long(self.last_error.as_ref().map_or(0, |error| error.number))
    }

    fn error_line(&self) -> Value {
        Value::Long(self.last_error_line)
    }

    fn error_text(&mut self, arguments: Vec<Argument>) -> Result<Value, RuntimeError> {
        let [argument] = self.bind_intrinsic_arguments(arguments, &["errornumber"])?;
        let Some(number) = argument else {
            return Ok(Value::Text(
                self.last_error
                    .as_ref()
                    .map_or_else(String::new, |error| error.message.clone()),
            ));
        };
        let number = self.scalar(number)?;
        let Value::Long(number) = self.coerce(number, &Type::Long)? else {
            unreachable!()
        };
        match number {
            0 => Ok(Value::Text(String::new())),
            ..=65_535 => Ok(Value::Text(self.builtin_error_description(number).into())),
            _ => Err(self.fault(crate::value::OVERFLOW)),
        }
    }

    fn set_err_property(&mut self, name: &str, value: Value) -> Result<(), RuntimeError> {
        let kind = match name {
            "lastdllerror" => return Err(self.fail(383, "Err.LastDllError is read-only")),
            "number" | "helpcontext" => Type::Long,
            "description" | "source" | "helpfile" => Type::String,
            _ => {
                return Err(self.fail(438, format!("Err does not expose writable property {name}")));
            }
        };
        let value = self.coerce(value, &kind)?;
        if matches!(value, Value::Utf16(_) | Value::ByteString(_)) {
            return Err(self.fail(5, "Error metadata requires a well-formed UTF-16 string"));
        }
        let error = self
            .last_error
            .get_or_insert_with(|| RuntimeError::new(0, None, ""));
        match (name, value) {
            ("number", Value::Long(number)) => error.number = number,
            ("description", Value::Text(description)) => error.message = description,
            ("helpcontext", Value::Long(context)) => {
                error
                    .raised
                    .get_or_insert_with(Default::default)
                    .help_context = context;
            }
            ("source", Value::Text(source)) => {
                error.raised.get_or_insert_with(Default::default).source = source;
            }
            ("helpfile", Value::Text(file)) => {
                error.raised.get_or_insert_with(Default::default).help_file = file;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    fn raised_error(&self) -> Option<&RaisedError> {
        self.last_error.as_ref()?.raised.as_deref()
    }

    fn raise_arguments(
        &mut self,
        scope: &mut Slots,
        arguments: &[Expression],
    ) -> Result<[Value; 5], RuntimeError> {
        const NAMES: [&str; 5] = ["number", "source", "description", "helpfile", "helpcontext"];
        if arguments.len() > NAMES.len() {
            return Err(self.fail(450, "Wrong argument count for Err.Raise"));
        }
        let mut values = std::array::from_fn(|_| Value::Missing);
        let mut assigned = [false; 5];
        let mut has_named = false;
        for (position, argument) in arguments.iter().enumerate() {
            let (index, argument) = match argument {
                Expression::NamedArgument(name, value) => {
                    has_named = true;
                    let index = NAMES
                        .iter()
                        .position(|expected| *expected == name)
                        .ok_or_else(|| {
                            self.fail(448, format!("Named argument not found: {name}"))
                        })?;
                    (index, value.as_ref())
                }
                _ if has_named => {
                    return Err(self.fail(450, "Positional argument after named argument"));
                }
                _ => (position, argument),
            };
            if assigned[index] {
                return Err(self.fail(450, format!("Argument specified twice: {}", NAMES[index])));
            }
            assigned[index] = true;
            let value = self.evaluate(scope, argument)?;
            values[index] = self.scalar(value)?;
        }
        Ok(values)
    }

    fn raise_error(&self, arguments: &[Value]) -> Result<RuntimeError, RuntimeError> {
        let [number, optional @ ..] = arguments else {
            return Err(self.fail(449, "Argument not optional"));
        };
        if *number == Value::Missing {
            return Err(self.fail(449, "Argument not optional"));
        }
        if optional.len() > 4 {
            return Err(self.fail(450, "Wrong argument count for Err.Raise"));
        }
        let to_long = |value: &Value| match self.coerce(value.clone(), &Type::Long)? {
            Value::Long(value) => Ok(value),
            _ => unreachable!(),
        };
        let number = to_long(number)?;
        if !(1..=65_535).contains(&number)
            && !(crate::value::VB_OBJECT_ERROR..=crate::value::VB_OBJECT_ERROR + 65_535)
                .contains(&number)
        {
            return Err(self.fail(5, "Invalid procedure call or argument"));
        }
        let optional = |i| optional.get(i).filter(|value| **value != Value::Missing);
        let text = |value: Option<&Value>, default: &str| {
            value.map_or_else(
                || Ok(default.to_owned()),
                |value| match self.coerce(value.clone(), &Type::String)? {
                    Value::Text(value) => Ok(value),
                    _ => Err(self.fail(5, "Error metadata requires a well-formed UTF-16 string")),
                },
            )
        };
        let previous = self.raised_error();
        let source = text(
            optional(0),
            previous
                .map(|error| error.source.as_str())
                .filter(|source| !source.is_empty())
                .unwrap_or("VBA"),
        )?;
        let description = text(
            optional(1),
            self.last_error
                .as_ref()
                .map(|error| error.message.as_str())
                .filter(|message| !message.is_empty())
                .unwrap_or_else(|| self.builtin_error_description(number)),
        )?;
        let help_file = text(optional(2), previous.map_or("", |error| &error.help_file))?;
        let help_context = optional(3).map_or_else(
            || Ok(previous.map_or(0, |error| error.help_context)),
            to_long,
        )?;
        let mut error = RuntimeError::new(number, self.range, description);
        error.raised = Some(Box::new(RaisedError {
            source,
            help_file,
            help_context,
        }));
        Ok(error)
    }

    fn loop_continues(
        &mut self,
        scope: &mut Slots,
        test: &LoopCondition,
    ) -> Result<bool, RuntimeError> {
        self.range = Some(test.range);
        Ok(self.condition(scope, &test.expression)? != test.until)
    }

    fn execute_loop(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
        mut first_target: Option<JumpTarget>,
    ) -> Result<Flow, RuntimeError> {
        let Instruction::Loop {
            condition,
            body,
            exit_do,
        } = &statement.kind
        else {
            unreachable!("execute_loop requires a Do or While statement");
        };
        let before = condition.as_ref().filter(|test| !test.after_body);
        let after = condition.as_ref().filter(|test| test.after_body);
        loop {
            self.range = Some(statement.range);
            self.tick()?;
            let flow = if let Some(target) = first_target.take() {
                self.execute_block(scope, body, procedure, BlockEntry::Jump(target))?
            } else {
                if let Some(test) = before
                    && !self.loop_continues(scope, test)?
                {
                    break;
                }
                self.block(scope, body, procedure)?
            };
            match flow {
                Flow::Continue => {}
                Flow::ExitLoop(LoopKind::Do) if *exit_do => break,
                flow => return Ok(flow),
            }
            if let Some(test) = after {
                let repeats = loop {
                    match self.loop_continues(scope, test) {
                        Ok(repeats) => break repeats,
                        Err(error) => match self.handle_block_error(scope, procedure, error)? {
                            // Resume at the faulting Loop condition, without rerunning its body.
                            Flow::ResumeCurrent => self.tick()?,
                            Flow::ResumeNext => break false,
                            flow => return Ok(flow),
                        },
                    }
                };
                if !repeats {
                    break;
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn for_numeric_value(&self, value: Value) -> Result<Value, RuntimeError> {
        if value.is_string() {
            return self.coerce(value, &Type::Double);
        }
        value.number().map_err(|fault| self.fault(fault))?;
        Ok(value)
    }

    fn execute_for(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
        first_target: Option<JumpTarget>,
    ) -> Result<Flow, RuntimeError> {
        let Instruction::For {
            name,
            start,
            end,
            step,
            body,
            next_range,
        } = &statement.kind
        else {
            unreachable!("execute_for requires a For statement");
        };
        let offset = statement.range.start;
        let mut advance = first_target.is_some();
        if let Some(target) = first_target {
            match self.execute_block(scope, body, procedure, BlockEntry::Jump(target))? {
                Flow::Continue => {}
                Flow::ExitLoop(LoopKind::For) => return Ok(Flow::Continue),
                flow => return Ok(flow),
            }
        } else {
            let initial = self.evaluate(scope, start)?;
            let end = self.evaluate(scope, end)?;
            let step_variant = step
                .as_ref()
                .is_some_and(|step| self.scalar_expression_is_variant(scope, step));
            let step = match step {
                Some(expression) => self.evaluate(scope, expression)?,
                None => Value::Integer(1),
            };
            let initial = self.scalar(initial)?;
            self.for_numeric_value(initial.clone())?;
            let end = self.scalar(end)?;
            let end = self.for_numeric_value(end)?;
            let step = self.scalar(step)?;
            let step = self.for_numeric_value(step)?;
            let ascending = step.number().map_err(|fault| self.fault(fault))? >= 0.;
            self.assign(scope, name, initial)?;
            procedure.for_bounds.borrow_mut().insert(
                offset,
                ForBounds {
                    end,
                    step,
                    step_variant,
                    ascending,
                },
            );
        }
        loop {
            self.range = Some(if advance { *next_range } else { statement.range });
            self.tick()?;
            let bounds = procedure
                .for_bounds
                .borrow()
                .get(&offset)
                .cloned()
                .ok_or_else(|| self.fail(92, "For loop not initialized"))?;
            let binding = self
                .variable_binding(scope, name)?
                .ok_or_else(|| self.fail(35, "For counter is unavailable"))?;
            if advance {
                let counter_variant = binding.declared_kind() == Type::Variant;
                loop {
                    let value = binding.slot.borrow().read();
                    let update = self
                        .binary_operation(
                            Binary::Add,
                            value,
                            bounds.step.clone(),
                            [counter_variant, bounds.step_variant],
                        )
                        .and_then(|next| self.assign(scope, name, next));
                    match update {
                        Ok(()) => break,
                        Err(error) => match self.handle_block_error(scope, procedure, error)? {
                            Flow::ResumeCurrent => {
                                self.range = Some(*next_range);
                                self.tick()?;
                            }
                            Flow::ResumeNext => return Ok(Flow::Continue),
                            flow => return Ok(flow),
                        },
                    }
                }
            }
            let value = binding.slot.borrow().read();
            let value = self.for_numeric_value(value)?;
            let limit_test = if bounds.ascending {
                Binary::Greater
            } else {
                Binary::Less
            };
            if value
                .binary(limit_test, bounds.end)
                .map_err(|fault| self.fault(fault))?
                == Value::Boolean(true)
            {
                return Ok(Flow::Continue);
            }
            match self.block(scope, body, procedure)? {
                Flow::Continue => advance = true,
                Flow::ExitLoop(LoopKind::For) => return Ok(Flow::Continue),
                flow => return Ok(flow),
            }
        }
    }

    fn execute_for_each(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
        first_target: Option<JumpTarget>,
    ) -> Result<Flow, RuntimeError> {
        let Instruction::ForEach {
            name,
            collection,
            body,
        } = &statement.kind
        else {
            unreachable!("execute_for_each requires a For Each statement");
        };
        let offset = statement.range.start;
        let _iteration;
        if let Some(target) = first_target {
            let owner = procedure
                .for_each
                .borrow()
                .get(&offset)
                .and_then(|state| state.array_owner.as_ref())
                .and_then(Weak::upgrade);
            _iteration = owner.map(ArrayIteration::begin);
            match self.execute_block(scope, body, procedure, BlockEntry::Jump(target))? {
                Flow::Continue => {}
                Flow::ExitLoop(LoopKind::For) => return Ok(Flow::Continue),
                flow => return Ok(flow),
            }
        } else {
            let counter_kind = self
                .variable_binding(scope, name)?
                .map(|binding| binding.declared_kind());
            match counter_kind.as_ref() {
                Some(kind) if !matches!(kind, Type::Variant | Type::Object | Type::Class(_)) => {
                    return Err(self.fail(13, "For Each requires a Variant or Object variable"));
                }
                None if self.current_module().explicit => {
                    return Err(self.fail(35, format!("Variable not defined: {name}")));
                }
                _ => {}
            }
            let owner = self.iteration_owner(scope, collection)?;
            _iteration = owner.clone().map(ArrayIteration::begin);
            let collection = self.evaluate(scope, collection)?;
            let mut host = None;
            let items: Box<dyn Iterator<Item = Value>> = match collection {
                Value::Array(array) => {
                    if counter_kind.is_some_and(|kind| kind != Type::Variant) {
                        return Err(self.fail(13, "For Each array iteration requires a Variant"));
                    }
                    Box::new(array.into_values())
                }
                Value::Instance(instance) => {
                    self.instance_session(&instance)?;
                    let values: Vec<_> = if instance.0.user_forms_collection {
                        self.loaded_user_forms().into_iter().map(Value::Instance).collect()
                    } else if let Some(entries) = &instance.0.collection {
                        entries.borrow().iter().map(|item| item.value.clone()).collect()
                    } else if let Some(dictionary) = &instance.0.dictionary {
                        dictionary.borrow().keys().cloned().collect()
                    } else if let Some(regexp) = &instance.0.regexp {
                        self.regexp_items(regexp)?
                    } else {
                        return Err(self.fail(438, "This object does not expose a VBA collection"));
                    };
                    Box::new(values.into_iter())
                }
                value => {
                    let handle = self.object(value)?;
                    let items = self
                        .host
                        .collection_items(handle)
                        .map_err(|error| self.host_error(error))?
                        .ok_or_else(|| {
                            self.fail(438, "This object does not expose a VBA collection")
                        })?;
                    host = Some((handle, 0));
                    Box::new(items.into_iter())
                }
            };
            procedure.for_each.borrow_mut().insert(
                offset,
                ForEachState {
                    items: Some(items),
                    array_owner: owner.as_ref().map(Rc::downgrade),
                    host,
                },
            );
        }
        loop {
            self.range = Some(statement.range);
            let (item, host) = {
                let mut loops = procedure.for_each.borrow_mut();
                let state = loops
                    .get_mut(&offset)
                    .ok_or_else(|| self.fail(92, "For loop not initialized"))?;
                let item = state.items.as_mut().and_then(Iterator::next);
                if item.is_none() {
                    state.items = None;
                }
                let host = state.host;
                state.host = host.map(|(collection, taken)| (collection, taken + 1));
                (item, host)
            };
            let Some(item) = item else {
                return Ok(Flow::Continue);
            };
            if let Some((collection, index)) = host
                && !self.host.collection_item_is_next(collection, index, &item).map_err(|error| self.host_error(error))?
            {
                if let Some(state) = procedure.for_each.borrow_mut().get_mut(&offset) {
                    state.items = None;
                }
                return Ok(Flow::Continue);
            }
            self.tick()?;
            self.assign(scope, name, item)?;
            match self.block(scope, body, procedure)? {
                Flow::Continue => {}
                Flow::ExitLoop(LoopKind::For) => return Ok(Flow::Continue),
                flow => return Ok(flow),
            }
        }
    }

    fn execute_with(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
        first_target: Option<JumpTarget>,
    ) -> Result<Flow, RuntimeError> {
        let Instruction::With { object, body } = &statement.kind else {
            unreachable!("execute_with requires a With statement");
        };
        let offset = statement.range.start;
        let (receiver, entry) = if let Some(target) = first_target {
            let receiver = procedure
                .with_receivers
                .borrow()
                .get(&offset)
                .cloned()
                .unwrap_or(WithReceiver {
                    value: Value::Nothing,
                    declared_type: None,
                    record: None,
                    _receivers: Vec::new(),
                });
            (receiver, BlockEntry::Jump(target))
        } else {
            let declared_type = self.declared_type(scope, object).or_else(|| {
                self.variant_expression(scope, object)
                    .then_some(Type::Variant)
            });
            let mut receivers = Vec::new();
            let (value, record) = if matches!(declared_type, Some(Type::Record(_))) {
                let argument = self.argument(scope, object)?;
                let argument = self.bind_reference_argument(argument, &mut receivers)?;
                let record = match &argument {
                    Argument::Variable(binding) => Some(binding.clone()),
                    _ => None,
                };
                let value = self.read_argument(argument)?;
                let record = record.or_else(|| match &value {
                    Value::Record(value_type) => Some(new_slot(Type::Record(value_type.layout.clone()), value.clone()).into()),
                    _ => None,
                });
                (value, record)
            } else {
                (self.evaluate(scope, object)?, None)
            };
            if !value.is_object() && !matches!(value, Value::Record(_)) {
                return Err(self.fail(424, "Object required"));
            }
            let declared_type = declared_type.or_else(|| match &value {
                Value::Instance(instance) => Some(Type::Class(instance.class_name().into())),
                Value::Object(_) => Some(Type::Object),
                _ => None,
            });
            let receiver = WithReceiver {
                value,
                declared_type,
                record,
                _receivers: receivers,
            };
            procedure
                .with_receivers
                .borrow_mut()
                .insert(offset, receiver.clone());
            (receiver, BlockEntry::Start)
        };
        self.with_objects.push(receiver);
        let result = self.execute_block(scope, body, procedure, entry);
        self.with_objects.pop();
        let flow = result?;
        if flow == Flow::Continue {
            procedure.with_receivers.borrow_mut().remove(&offset);
        }
        self.terminate_unreferenced()?;
        Ok(flow)
    }

    fn matches_case(
        &mut self,
        scope: &mut Slots,
        value: &Value,
        value_is_variant: bool,
        clause: &CaseClause,
    ) -> Result<bool, RuntimeError> {
        let mut compare = |operator, expression: &Expression| {
            let candidate_is_variant = self.scalar_expression_is_variant(scope, expression);
            let candidate = self.evaluate(scope, expression)?;
            let candidate = self.scalar(candidate)?;
            self.binary_operation(
                operator,
                value.clone(),
                candidate,
                [value_is_variant, candidate_is_variant],
            )
        };
        let result = match clause {
            CaseClause::Comparison(comparison, expression) => compare(*comparison, expression)?,
            CaseClause::Between(start, end) => {
                let lower = compare(Binary::GreaterEqual, start)?;
                let upper = compare(Binary::LessEqual, end)?;
                lower
                    .binary(Binary::And, upper)
                    .map_err(|fault| self.fault(fault))?
            }
        };
        Ok(result == Value::Boolean(true))
    }

    fn block(
        &mut self,
        scope: &mut Slots,
        statements: &[Statement],
        procedure: &ProcedureExecution<'_>,
    ) -> Result<Flow, RuntimeError> {
        self.execute_block(scope, statements, procedure, BlockEntry::Start)
    }

    fn execute_block(
        &mut self,
        scope: &mut Slots,
        statements: &[Statement],
        procedure: &ProcedureExecution<'_>,
        entry: BlockEntry,
    ) -> Result<Flow, RuntimeError> {
        let procedure_root = std::ptr::eq(statements, procedure.statements);
        let (mut position, mut pending) = match entry {
            BlockEntry::Start => (0, None),
            BlockEntry::Jump(target) => (0, Some(Flow::Jump(target))),
        };
        let mut labels = None;
        loop {
            let flow = if let Some(flow) = pending.take() {
                flow
            } else {
                let Some(statement) = statements.get(position) else {
                    break;
                };
                position += 1;
                self.range = Some(statement.range);
                self.tick()?;
                let pause = matches!(statement.kind, Instruction::Stop);
                if (self.debugging || pause)
                    && let Some(next) =
                        self.debug_statement(procedure, statement.range, scope, pause)?
                {
                    pending = Some(Flow::Jump(JumpTarget::Statement(next)));
                    continue;
                }
                if let Some(recorder) = &mut self.recorder {
                    recorder.record(TraceKind::Statement, self.range, Some(scope));
                }
                let result = self
                    .execute_statement(scope, statement, procedure)
                    .and_then(|flow| {
                        self.dispatch_host_events()?;
                        match flow {
                            Flow::Return if procedure.gosub_depth.get() == 0 => {
                                Err(self.fail(3, "Return without GoSub"))
                            }
                            _ => Ok(flow),
                        }
                    });
                match result {
                    Ok(flow) => flow,
                    Err(error) => match self.handle_block_error(scope, procedure, error)? {
                        Flow::ResumeNext => continue,
                        Flow::ResumeCurrent => {
                            position -= 1;
                            continue;
                        }
                        flow => flow,
                    },
                }
            };
            match flow {
                Flow::Continue => {}
                Flow::Jump(target) => {
                    let next = match &target {
                        JumpTarget::Label(label) => labels
                            .get_or_insert_with(|| block_labels(statements))
                            .get(label.as_str())
                            .map(|index| index + 1),
                        JumpTarget::Statement(_) => {
                            statements.iter().position(|stmt| target.matches(stmt))
                        }
                    };
                    if let Some(next) = next {
                        position = next;
                    } else if let Some((parent, branch)) = branch_entry(statements, &target) {
                        position = parent + 1;
                        let statement = &statements[parent];
                        let result = match statement.kind {
                            Instruction::Loop { .. } => {
                                self.execute_loop(scope, statement, procedure, Some(target))
                            }
                            Instruction::For { .. } => {
                                self.execute_for(scope, statement, procedure, Some(target))
                            }
                            Instruction::ForEach { .. } => {
                                self.execute_for_each(scope, statement, procedure, Some(target))
                            }
                            Instruction::With { .. } => {
                                self.execute_with(scope, statement, procedure, Some(target))
                            }
                            _ => self.execute_block(
                                scope,
                                branch,
                                procedure,
                                BlockEntry::Jump(target),
                            ),
                        };
                        match result {
                            Ok(flow) => pending = Some(flow),
                            Err(error) => match self.handle_block_error(scope, procedure, error)? {
                                Flow::ResumeNext => continue,
                                Flow::ResumeCurrent => position = parent,
                                flow => pending = Some(flow),
                            },
                        }
                    } else {
                        return Ok(Flow::Jump(target));
                    }
                }
                Flow::GoSub(label) => {
                    match self.gosub_at_procedure_scope(scope, procedure, &label)? {
                        Flow::Return => {}
                        flow => return Ok(flow),
                    }
                }
                Flow::ResumeAt(label) if procedure_root && !self.error_handler.active => {
                    pending = Some(Flow::Jump(JumpTarget::Label(label)));
                }
                flow => return Ok(flow),
            }
        }
        Ok(Flow::Continue)
    }

    fn gosub_at_procedure_scope(
        &mut self,
        scope: &mut Slots,
        procedure: &ProcedureExecution<'_>,
        label: &str,
    ) -> Result<Flow, RuntimeError> {
        let depth = procedure.gosub_depth.get();
        procedure.gosub_depth.set(depth + 1);
        let result = self.execute_from_entry(
            scope,
            procedure,
            BlockEntry::Jump(JumpTarget::Label(label.into())),
        );
        procedure.gosub_depth.set(depth);
        result.map(|flow| {
            if flow == Flow::Continue {
                Flow::ExitProcedure
            } else {
                flow
            }
        })
    }

    fn execute_from_entry(
        &mut self,
        scope: &mut Slots,
        procedure: &ProcedureExecution<'_>,
        entry: BlockEntry,
    ) -> Result<Flow, RuntimeError> {
        if self.depth >= MAX_CALL_DEPTH {
            return Err(self.fail(28, "VBA execution depth exceeded"));
        }
        self.depth += 1;
        // Preserve suspended With receivers for Return and statement-relative Resume.
        let suspended = self.with_objects.split_off(procedure.with_base);
        let result = self.execute_block(scope, procedure.statements, procedure, entry);
        self.with_objects.extend(suspended);
        self.depth -= 1;
        result
    }

    fn debug_statement(
        &mut self,
        procedure: &ProcedureExecution<'_>,
        range: SourceRange,
        scope: &Slots,
        forced: bool,
    ) -> Result<Option<usize>, RuntimeError> {
        let module = self
            .current
            .as_ref()
            .map(ClassObject::class_name)
            .or(self.sessions[self.active].project_name.as_deref());
        let depth = self.depth.saturating_sub(1);
        let location = DebugLocation {
            procedure: procedure.name,
            module,
            range,
            depth,
            frame_id: self.debug_frame,
        };
        let module_code = Rc::clone(self.current_module());
        let compare_text = module_code.compare_text;
        if let Some(frame) = self.debug_frame_slots.last_mut() {
            frame.refresh(scope);
        }
        let today = if self.host.debugger().is_some() { self.local_date() } else { None };
        let Some(debugger) = self.host.debugger() else {
            return if forced {
                Err(self.abort_debugger())
            } else {
                Ok(None)
            };
        };
        let breakpoint = debugger.has_breakpoint(location);
        let stepping = match self.debug_step {
            DebugStep::Continue => false,
            DebugStep::Into => true,
            DebugStep::AtDepth(target) => depth <= target,
        };
        let changed = self.debug_watch.as_mut().and_then(|watch| {
            watch
                .changed()
                .then(|| (watch.frame_id, watch.name.clone()))
        });
        let fields = self.current.as_ref().map(|object| object.0.fields.borrow());
        let owner = fields
            .as_deref()
            .unwrap_or(&self.sessions[self.active].globals);
        let expressions = || {
            DebugExpressionContext::new(
                today,
                scope,
                owner,
                fields.is_some(),
                &module_code,
                &self.regional,
                compare_text.then_some(&self.collator),
            )
        };
        let mut conditional_stop =
            debugger.check_break_conditions(location, &mut |condition| expressions().condition_value(condition));
        if !forced && !breakpoint && !stepping && changed.is_none() && conditional_stop.is_none() {
            return Ok(None);
        }
        let mut rejected_line = None;
        let action = loop {
            let action = debugger.stopped(DebugStop {
                location,
                breakpoint,
                conditional_stop: conditional_stop.take(),
                local_changed: changed.as_ref().map(|(frame_id, name)| DebugLocalWatch {
                    frame_id: *frame_id,
                    name,
                }),
                watch_frame_alive: self.debug_watch.is_some(),
                locals: snapshot_locals(scope),
                locals_truncated: scope.len() > MAX_TRACE_LOCALS,
                rejected_line,
                call_stack: &self.debug_stack,
                frame_slots: &self.debug_frame_slots,
                expressions: expressions(),
            });
            let selection = debugger.watched_local();
            if self.debug_watch.as_ref().map(ActiveLocalWatch::selection) != selection {
                self.debug_watch = selection
                    .filter(|watch| watch.frame_id == self.debug_frame)
                    .and_then(|watch| {
                        let slot = &scope.get(watch.name)?.slot;
                        let previous = slot.borrow().inspect_watchable(Value::clone)?;
                        Some(ActiveLocalWatch {
                            frame_id: watch.frame_id,
                            name: watch.name.to_owned(),
                            slot: Rc::downgrade(slot),
                            previous,
                        })
                    });
            }
            let (line, offset) = match action {
                DebugAction::SetNextStatement { line } => (line, None),
                DebugAction::SetNextStatementAt { offset, line } => (line, Some(offset)),
                _ => break action,
            };
            if let Some(next) = procedure.next_statement(procedure.statements, line, offset) {
                self.debug_step = DebugStep::Into;
                return Ok(Some(next));
            }
            rejected_line = Some(line);
        };
        drop(fields);
        self.debug_step = match action {
            DebugAction::Continue => DebugStep::Continue,
            DebugAction::StepInto => DebugStep::Into,
            DebugAction::StepOver => DebugStep::AtDepth(depth),
            DebugAction::StepOut if depth > 0 => DebugStep::AtDepth(depth - 1),
            DebugAction::StepOut => DebugStep::Continue,
            DebugAction::SetNextStatement { .. } | DebugAction::SetNextStatementAt { .. } => {
                unreachable!("relocation handled above")
            }
            DebugAction::Stop => return Err(self.abort_debugger()),
        };
        Ok(None)
    }

    fn abort_debugger(&mut self) -> RuntimeError {
        self.debug_aborted = true;
        self.fail(18, "Execution stopped by the debugger")
    }

    fn handle_block_error(
        &mut self,
        scope: &mut Slots,
        procedure: &ProcedureExecution<'_>,
        error: RuntimeError,
    ) -> Result<Flow, RuntimeError> {
        if self.ended
            || self.debug_aborted
            || self.error_handler.active
            || error.raised.is_none() && matches!(error.number, 14 | 28 | 35)
            || matches!(self.error_handler.mode, ErrorMode::Disabled)
        {
            return Err(error);
        }
        if let Some(recorder) = &mut self.recorder {
            recorder.record(TraceKind::Error(error.number), error.range, Some(scope));
        }
        // A callee restores its caller's position when unwinding. Erl uses
        // the handling procedure's position while diagnostics keep the origin.
        self.last_error_line = self
            .range
            .map_or(0, |range| procedure.numbered_line(range.start));
        self.last_error = Some(error);
        let ErrorMode::Label(label) = &self.error_handler.mode else {
            return Ok(Flow::ResumeNext);
        };
        let entry = BlockEntry::Jump(JumpTarget::Label(label.clone()));
        self.error_handler.active = true;
        match self.execute_from_entry(scope, procedure, entry)? {
            Flow::Continue | Flow::ExitProcedure => Ok(Flow::ExitProcedure),
            flow @ (Flow::ResumeCurrent | Flow::ResumeNext | Flow::ResumeAt(_)) => {
                self.error_handler.active = false;
                self.last_error = None;
                self.last_error_line = 0;
                Ok(flow)
            }
            flow => Ok(flow),
        }
    }

    fn dispatch_host_events(&mut self) -> Result<(), RuntimeError> {
        loop {
            if self.host.pending_project_calculation() {
                self.calculate_project_cells(None, false)?;
            }
            let events = self.host.take_pending_events();
            if events.is_empty() {
                return Ok(());
            }
            for event in events {
                self.tick()?;
                if let Some(identity) = self.host.project_form_event(&event) {
                    let instance = self.loaded_user_forms().into_iter()
                        .find(|form| form.0.form_load_order.get() == identity);
                    let result = if let Some(instance) = instance {
                        if event.procedure.is_empty() {
                            self.unload_user_form(instance, 0)?;
                            continue;
                        }
                        let module = Rc::clone(&instance.0.module.code);
                        let name = event.procedure.to_ascii_lowercase();
                        if let Some(callback) = module.procedures.iter().find(|procedure| {
                            procedure.name == name && procedure.property.is_none()
                                && procedure.returns.is_none()
                                && procedure.parameters.len() == event.arguments.len()
                        }) {
                            self.call_on_instance(instance, callback,
                                event.arguments.iter().cloned().map(Argument::Value).collect()).map(|_| ())
                        } else {
                            Ok(())
                        }
                    } else {
                        Ok(())
                    };
                    let finish = self.host.finish_project_form_event(&event, result.is_ok());
                    result?;
                    finish.map_err(|error| self.host_error(error))?;
                    continue;
                }
                if let Some((source, name)) = self.host.event_connection_point(&event) {
                    if self.host.prepare_event(&event).map_err(|error| self.host_error(error))? {
                        let writable = self.host.writable_connection_argument(&event)
                            .filter(|index| *index < event.arguments.len())
                            .map(|index| (index, in_out_slot(&event.arguments[index])));
                        let result = self.invoke_event_handlers(
                            &Value::Object(source),
                            &name.to_ascii_lowercase(),
                            EventArguments::Host {
                                values: &event.arguments,
                                writable: writable.as_ref().map(|(index, slot)| (*index, slot)),
                            },
                        );
                        if let Some((_, slot)) = writable {
                            self.host.finish_connection_argument(&event, slot.borrow().read());
                        }
                        self.host.leave_event(&event);
                        result?;
                    }
                    continue;
                }
                let target = match event.route {
                    Some(route) => self.routes.get(&route).copied().ok_or_else(|| {
                        self.fail(35, "The routed VBA event module is unavailable")
                    })?,
                    None => self.active,
                };
                let module = Rc::clone(&self.sessions[target].module.code);
                let name = event.procedure.to_lowercase();
                let callback = module.procedures.iter().find(|procedure| {
                    procedure.name == name
                        && procedure.property.is_none()
                        && procedure.returns.is_none()
                        && procedure.parameters.len() == event.arguments.len()
                });
                if !self
                    .host
                    .prepare_event(&event)
                    .map_err(|error| self.host_error(error))?
                {
                    continue;
                }
                let result = if let Some(procedure) = callback {
                    let previous = std::mem::replace(&mut self.active, target);
                    let current = self.current.take();
                    let with_objects = std::mem::take(&mut self.with_objects);
                    let arguments = event
                        .arguments
                        .iter()
                        .cloned()
                        .map(Argument::Value)
                        .collect();
                    let result = self.enter_procedure(procedure, arguments).map(|_| ());
                    self.with_objects = with_objects;
                    self.current = current;
                    self.active = previous;
                    result
                } else if event.route.is_some() {
                    Err(self.fail(450, format!("Invalid VBA event handler signature: {name}")))
                } else {
                    Ok(())
                };
                self.host.finish_event(&event, result.is_ok());
                result?;
            }
        }
    }

    fn computed_branch(
        &mut self,
        scope: &mut Slots,
        selector: &Expression,
        destinations: &[String],
        subroutine: bool,
    ) -> Result<Flow, RuntimeError> {
        let selector = self.evaluate(scope, selector)?;
        let selector = self.scalar(selector)?;
        let Value::Integer(index) = self.coerce(selector, &Type::Integer)? else {
            unreachable!("conversion to Integer succeeded");
        };
        if !(0..=255).contains(&index) {
            return Err(self.fail(5, "Invalid procedure call or argument"));
        }
        if index == 0 {
            return Ok(Flow::Continue);
        }
        let Some(label) = destinations.get(index as usize - 1) else {
            return Ok(Flow::Continue);
        };
        Ok(if subroutine {
            Flow::GoSub(label.clone())
        } else {
            Flow::Jump(JumpTarget::Label(label.clone()))
        })
    }

    fn execute_statement(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
    ) -> Result<Flow, RuntimeError> {
        // Keep call dispatch separate from the larger statement frame so a
        // recursive VBA procedure reaches the runtime depth check first.
        match &statement.kind {
            Instruction::Assign(name, expression) => {
                let mut fault = None;
                let value = self.evaluate_expression(scope, expression, Some(&mut fault))?;
                self.store(scope, name, value)?;
                if let Some(fault) = fault {
                    return Err(self.fault(fault));
                }
            }
            Instruction::RaiseEvent(name, items) => {
                self.raise_event(scope, name, items)?;
            }
            Instruction::Invoke(name, items) => {
                let arguments = self.arguments(scope, items)?;
                self.call(name, arguments, false)?;
            }
            Instruction::Evaluate(Expression::Member {
                object,
                name,
                arguments,
            }) if name == "randomize"
                && (self.is_vba_library_root(scope, object)?
                    || self.vba_standard_module(scope, object)? == Some(VbaModule::Math)) =>
            {
                let arguments = self.arguments(scope, arguments)?;
                let [seed] = self.bind_intrinsic_arguments(arguments, &["number"])?;
                self.randomize(seed)?;
            }
            Instruction::Evaluate(expression) => {
                self.evaluate(scope, expression)?;
            }
            Instruction::Branch { arms, otherwise } => {
                let mut selected = otherwise.as_slice();
                for arm in arms {
                    self.range = Some(arm.range);
                    self.tick()?;
                    if self.condition(scope, &arm.test)? {
                        selected = &arm.body;
                        break;
                    }
                }
                let flow = self.block(scope, selected, procedure)?;
                if flow != Flow::Continue {
                    return Ok(flow);
                }
            }
            _ => return self.execute_other_statement(scope, statement, procedure),
        }
        Ok(Flow::Continue)
    }

    fn execute_other_statement(
        &mut self,
        scope: &mut Slots,
        statement: &Statement,
        procedure: &ProcedureExecution<'_>,
    ) -> Result<Flow, RuntimeError> {
        match &statement.kind {
            Instruction::Declare { .. } | Instruction::Label(_) => {}
            Instruction::ReDim { preserve, arrays } => {
                for array in arrays {
                    self.resize_array(scope, array, *preserve)?;
                    self.terminate_unreferenced()?;
                }
            }
            Instruction::Erase(targets) => {
                for target in targets {
                    let (slot, _receiver) = match self.resolve_array_target(scope, target)? {
                        Some(Argument::Variable(Binding { slot, .. })) => (slot, None),
                        Some(Argument::Field(slot, receiver)) => (slot, Some(receiver)),
                        None if let Expression::Name(name) = target => {
                            return Err(self.fail(35, format!("Variable not defined: {name}")));
                        }
                        _ => unreachable!("array target resolves to a variable or field"),
                    };
                    let mut slot = slot.borrow_mut();
                    let is_array = if slot.element.is_some() || slot.record_field.is_some() {
                        matches!(slot.read(), Value::Array(_))
                    } else {
                        matches!(slot.value, Value::Array(_))
                    };
                    if slot.param_entries.is_some() || !is_array {
                        return Err(self.fail(13, "Erase requires a regular array"));
                    }
                    let value = Value::default_for(&slot.kind);
                    slot.write(value).map_err(|fault| self.fault(fault))?;
                    drop(slot);
                    self.terminate_unreferenced()?;
                }
            }
            Instruction::Randomize(seed) => {
                let seed = seed
                    .as_ref()
                    .map(|seed| self.evaluate(scope, seed))
                    .transpose()?;
                self.randomize(seed)?;
            }
            Instruction::GoTo(label) => return Ok(Flow::Jump(JumpTarget::Label(label.clone()))),
            Instruction::GoSub(label) => return Ok(Flow::GoSub(label.clone())),
            Instruction::ComputedBranch {
                selector,
                destinations,
                subroutine,
            } => return self.computed_branch(scope, selector, destinations, *subroutine),
            Instruction::Return => return Ok(Flow::Return),
            Instruction::OnErrorResumeNext(enabled) => {
                self.error_handler.mode = if *enabled {
                    ErrorMode::ResumeNext
                } else {
                    ErrorMode::Disabled
                };
                self.last_error = None;
                self.last_error_line = 0;
            }
            Instruction::OnErrorGoTo(label) => {
                self.error_handler.mode = ErrorMode::Label(label.clone());
                self.last_error = None;
                self.last_error_line = 0;
            }
            Instruction::Error(number) => {
                let number = self.evaluate(scope, number)?;
                let number = self.scalar(number)?;
                let Value::Long(number) = self.coerce(number, &Type::Long)? else {
                    unreachable!()
                };
                if !(1..=65_535).contains(&number) {
                    return Err(self.fail(5, "Error number must be in the range 1 to 65535"));
                }
                let mut error =
                    RuntimeError::new(number, self.range, self.builtin_error_description(number));
                error.raised = Some(Box::new(RaisedError {
                    source: "VBA".into(),
                    ..Default::default()
                }));
                return Err(error);
            }
            Instruction::ResumeCurrent | Instruction::ResumeNext | Instruction::ResumeAt(_) => {
                if !self.error_handler.active {
                    return Err(self.fail(20, "Resume without error"));
                }
                return Ok(match &statement.kind {
                    Instruction::ResumeAt(label) => Flow::ResumeAt(label.clone()),
                    Instruction::ResumeNext => Flow::ResumeNext,
                    _ => Flow::ResumeCurrent,
                });
            }
            Instruction::AlignString {
                target,
                value,
                right,
            } => {
                let value = self.evaluate(scope, value)?;
                self.align_string(scope, target, value, *right)?;
            }
            Instruction::Set(target, expression) => {
                let value = self.evaluate(scope, expression)?;
                self.set_reference(scope, target, value)?;
                self.terminate_unreferenced()?;
            }
            Instruction::Assign(..)
            | Instruction::Branch { .. }
            | Instruction::Evaluate(_)
            | Instruction::RaiseEvent(..)
            | Instruction::Invoke(..) => {
                unreachable!()
            }
            Instruction::Print(items) => {
                self.print_items(scope, items)?;
            }
            Instruction::Assert(condition) => {
                if !self.condition(scope, condition)?
                    && let Some(next) =
                        self.debug_statement(procedure, statement.range, scope, true)?
                {
                    return Ok(Flow::Jump(JumpTarget::Statement(next)));
                }
            }
            Instruction::OpenInput { path, number, mode, record_length } => {
                let path = self.evaluate(scope, path)?;
                let path = self.string_argument(path)?;
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                if self.file_mode(number).is_ok() {
                    return Err(self.fail(55, "File already open"));
                }
                let readable = matches!(mode, InputMode::BinaryReadWrite | InputMode::RandomReadWrite);
                let writing = readable || matches!(mode, InputMode::Output | InputMode::Append | InputMode::BinaryOutput | InputMode::RandomOutput);
                let length = record_length.as_ref().map(|expression| self.evaluate(scope, expression)).transpose()?;
                let mode = match mode {
                    InputMode::Sequential => OpenFileMode::Sequential,
                    InputMode::Output => OpenFileMode::Output,
                    InputMode::Append => OpenFileMode::Append,
                    InputMode::Binary | InputMode::BinaryOutput | InputMode::BinaryReadWrite => OpenFileMode::Binary,
                    InputMode::Random | InputMode::RandomOutput | InputMode::RandomReadWrite => {
                        let length = self.file_position(length.unwrap_or(Value::Long(128)))?;
                        if length > 32767 {
                            return Err(self.fault(binary_input::BAD_RECORD));
                        }
                        OpenFileMode::Random(length)
                    }
                };
                if writing {
                    let (writer, position) = if matches!(mode, OpenFileMode::Append) {
                        let writer = self.host.append_file_output(&path).map_err(|error| self.host_error(error))?;
                        let length = writer.metadata().map_err(|_| self.fail(57, "Device I/O error"))?.len();
                        if length > u64::from(MAX_FILE_OUTPUT) {
                            return Err(self.fail(6, "VBA append file exceeds the output limit"));
                        }
                        (writer, length as u32)
                    } else {
                        (self.host.create_file_output(&path, readable).map_err(|error| self.host_error(error))?, 0)
                    };
                    self.sessions[0].output_files.insert(number, OpenOutputFile {
                        path, writer, count: position, width: 0, column: 0, mode, readable, position,
                    });
                    return Ok(Flow::Continue);
                }
                let input = self.host.open_sequential_input(&path).map_err(|error| self.host_error(error))?;
                self.sessions[0].input_files.insert(number, OpenInputFile { path, input, mode });
            }
            Instruction::PrintOutput { number, items } => {
                let value = self.evaluate(scope, number)?;
                let number = self.file_number(value)?;
                self.print_file(scope, number, items)?;
            }
            Instruction::OutputWidth { number, width } => {
                let value = self.evaluate(scope, number)?;
                let number = self.file_number(value)?;
                let width = self.print_position(scope, width)?;
                if !(0..=255).contains(&width) {
                    return Err(self.fail(5, "Output width requires a value between 0 and 255"));
                }
                if !self.file_mode(number)?.sequential_output() {
                    return Err(self.fail(54, "Width # requires a sequential output file"));
                }
                self.sessions[0].output_files.get_mut(&number).expect("open output file").width = width as usize;
            }
            Instruction::WriteOutput { number, values } => {
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                self.write_file_fields(scope, number, values)?;
            }
            Instruction::PutOutput { number, position, source } => {
                let value = self.evaluate(scope, number)?;
                let number = self.file_number(value)?;
                let position = position.as_ref().map(|value| {
                    let value = self.evaluate(scope, value)?;
                    self.file_position(value)
                }).transpose()?;
                self.put_output(scope, number, position, source)?;
            }
            Instruction::GetInput { number, position, target } => {
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                let position = position.as_ref().map(|value| {
                    let value = self.evaluate(scope, value)?;
                    self.file_position(value)
                }).transpose()?;
                self.get_input(scope, number, position, target)?;
            }
            Instruction::CloseFiles(numbers) => {
                if numbers.is_empty() {
                    self.sessions[0].input_files.clear();
                    self.sessions[0].output_files.clear();
                } else {
                    for number in numbers {
                        let number = self.evaluate(scope, number)?;
                        let number = self.file_number(number)?;
                        self.sessions[0].input_files.remove(&number);
                        self.sessions[0].output_files.remove(&number);
                    }
                }
            }
            Instruction::SeekFile { number, position } => {
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                let mode = self.file_mode(number)?;
                let position = self.evaluate(scope, position)?;
                let position = self.file_position(position)?;
                self.seek_file(number, mode, position)?;
            }
            Instruction::LineInput { number, target } => {
                if self.declared_type(scope, target).is_some_and(|kind| {
                    !matches!(kind, Type::String | Type::FixedString(_) | Type::Variant)
                }) {
                    return Err(self.fail(13, "Line Input requires a String or Variant target"));
                }
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                self.require_sequential_input(number)?;
                let line = self.read_input_line(number)?;
                self.store(scope, target, Value::Text(line))?;
            }
            Instruction::InputFields { number, targets } => {
                let number = self.evaluate(scope, number)?;
                let number = self.file_number(number)?;
                self.require_sequential_input(number)?;
                self.input_fields(scope, number, targets)?;
            }
            Instruction::With { .. } => {
                return self.execute_with(scope, statement, procedure, None);
            }
            Instruction::Select {
                value,
                cases,
                otherwise,
            } => {
                let value_is_variant = self.scalar_expression_is_variant(scope, value);
                let value = self.evaluate(scope, value)?;
                let value = self.scalar(value)?;
                if value != Value::Null {
                    for case in cases {
                        self.range = Some(case.range);
                        for clause in &case.clauses {
                            self.tick()?;
                            if self.matches_case(scope, &value, value_is_variant, clause)? {
                                return self.block(scope, &case.body, procedure);
                            }
                        }
                    }
                }
                return self.block(scope, otherwise, procedure);
            }
            Instruction::Loop { .. } => {
                return self.execute_loop(scope, statement, procedure, None);
            }
            Instruction::ForEach { .. } => {
                return self.execute_for_each(scope, statement, procedure, None);
            }
            Instruction::For { .. } => {
                return self.execute_for(scope, statement, procedure, None);
            }
            Instruction::ExitLoop(kind) => return Ok(Flow::ExitLoop(*kind)),
            Instruction::ExitProcedure => return Ok(Flow::ExitProcedure),
            Instruction::Stop => {}
            Instruction::EndProject => {
                self.ended = true;
                return Err(self.fail(18, "Execution ended"));
            }
        }
        Ok(Flow::Continue)
    }
}

fn check_class_types(
    code: &ModuleCode,
    has_class: &impl Fn(&str) -> bool,
) -> Result<(), SourceError> {
    fn check_name(
        name: &str,
        range: SourceRange,
        has_class: &impl Fn(&str) -> bool,
    ) -> Result<(), SourceError> {
        if crate::syntax::host_type(name).is_none() && !has_class(name) {
            return Err(SourceError {
                range,
                message: format!("Unknown or unsupported VBA type {name}"),
            });
        }
        Ok(())
    }

    fn check(
        kind: &Type,
        range: SourceRange,
        has_class: &impl Fn(&str) -> bool,
    ) -> Result<(), SourceError> {
        // limit-ok: type nesting bounded by parsed declaration grammar and RecordType.depth <= 32
        if let Type::Array(element, _) = kind {
            return check(element, range, has_class);
        }
        if let Type::Class(name) = kind {
            check_name(name, range, has_class)?;
        }
        Ok(())
    }

    fn inspect(body: &[Statement], has_class: &impl Fn(&str) -> bool) -> Result<(), SourceError> {
        // limit-ok: statement block nesting capped at 64 in syntax::block_depth
        for statement in body {
            match &statement.kind {
                Instruction::Declare { variables, .. } => {
                    for declaration in variables {
                        check(&declaration.kind, declaration.range, has_class)?;
                    }
                }
                Instruction::ReDim { arrays, .. } => {
                    for array in arrays {
                        if let Some(element) = &array.element {
                            check(element, statement.range, has_class)?;
                        }
                    }
                }
                Instruction::Branch { arms, otherwise } => {
                    for arm in arms {
                        inspect(&arm.body, has_class)?;
                    }
                    inspect(otherwise, has_class)?;
                }
                Instruction::Select {
                    cases, otherwise, ..
                } => {
                    for case in cases {
                        inspect(&case.body, has_class)?;
                    }
                    inspect(otherwise, has_class)?;
                }
                Instruction::For { body, .. }
                | Instruction::ForEach { body, .. }
                | Instruction::Loop { body, .. }
                | Instruction::With { body, .. } => inspect(body, has_class)?,
                _ => {}
            }
        }
        Ok(())
    }

    for parameter in code.events.values().flatten() {
        let declaration = &parameter.declaration;
        check(&declaration.kind, declaration.range, has_class)?;
    }
    for declaration in &code.declarations {
        check(&declaration.kind, declaration.range, has_class)?;
    }
    for procedure in &code.procedures {
        for parameter in &procedure.parameters {
            check(
                &parameter.declaration.kind,
                parameter.declaration.range,
                has_class,
            )?;
        }
        if let Some(kind) = &procedure.returns {
            check(kind, procedure.return_range, has_class)?;
        }
        inspect(&procedure.body, has_class)?;
    }
    for (name, range) in &code.expression_classes {
        check_name(name, *range, has_class)?;
    }
    Ok(())
}

fn simple_procedure_matches(procedure: &Procedure, name: &str, two_index_arguments: bool) -> bool {
    // MS-VBAL 5.6.10 ignores a parameterless scalar Left in this index expression.
    let ignored_left = two_index_arguments
        && procedure.name == "left"
        && procedure.parameters.is_empty()
        && procedure.param_array.is_none()
        && !matches!(
            procedure.returns,
            Some(Type::Class(_) | Type::Object | Type::Variant)
        );
    procedure.matches_name(Type::identifier_suffix(name).0)
        && readable_procedure(procedure)
        && !ignored_left
}

fn returns_indexable_value(procedure: &Procedure) -> bool {
    procedure.parameters.is_empty()
        && procedure.param_array.is_none()
        && matches!(
            procedure.returns,
            Some(Type::Class(_) | Type::Object | Type::Variant | Type::Array(..))
        )
}

fn readable_procedure(procedure: &Procedure) -> bool {
    matches!(procedure.property, None | Some(PropertyKind::Get))
}

fn lifecycle_handler<'a>(module: &'a ModuleCode, name: &str) -> Option<&'a Procedure> {
    module.procedures.iter().find(|proc| {
        proc.external.is_none()
            && proc.name == name
            && proc.property.is_none()
            && proc.parameters.is_empty()
            && proc.param_array.is_none()
            && proc.returns.is_none()
    })
}

fn declare_locals(
    scope: &mut Slots,
    statics: &mut Slots,
    statements: &[Statement],
) -> Result<(), RuntimeError> {
    visit_locals(statements, &mut |declaration, persistent, range| {
        if !persistent {
            return declare(scope, declaration);
        }
        let name = &declaration.name;
        if scope.contains_key(name) {
            return Err(RuntimeError::new(
                35,
                Some(range),
                format!("Duplicate declaration {name}"),
            ));
        }
        let slot = statics
            .entry(name.clone())
            .or_insert_with(|| declaration_slot(declaration).into());
        scope.insert(name.clone(), slot.clone());
        Ok(())
    })
}

fn procedure_release_order(procedure: &Procedure, scope: &mut Slots, code_page: u16) -> Result<Vec<Binding>, RuntimeError> {
    let mut take_reference = |name: &str| {
        scope.remove(name).filter(|binding| {
            matches!(binding.slot.borrow().value, Value::Instance(_) | Value::Array(_))
        })
    };
    // Parameters survive local teardown and then release in signature order.
    let parameters: Vec<_> = procedure.parameters.iter().map(|p| &p.declaration)
        .chain(procedure.param_array.iter()).filter_map(|p| take_reference(&p.name)).collect();
    let mut locals = Vec::new();
    let mut take_local = |name: &str| {
        if let Some(binding) = take_reference(name) {
            locals.push((local_release_bucket(name, code_page), binding));
        }
    };
    visit_statements(&procedure.body, &mut |statement| {
        match &statement.kind {
            Instruction::Declare { variables, persistent: false } => {
                for variable in variables { take_local(&variable.name); }
            }
            Instruction::Set(Expression::Name(name), _) | Instruction::Assign(Expression::Name(name), _)
                | Instruction::ForEach { name, .. } => take_local(name),
            Instruction::ReDim { arrays, .. } => {
                for array in arrays {
                    if let Expression::Name(name) = &array.target { take_local(name); }
                }
            }
            _ => {}
        }
        Ok::<_, RuntimeError>(())
    })?;
    // Excel scans buckets in ascending order, newest declaration first within each.
    locals.reverse();
    locals.sort_by_key(|(bucket, _)| *bucket);
    Ok(locals.into_iter().map(|(_, binding)| binding).chain(parameters).collect())
}

// Excel visits the 16 symbol buckets by the low bits of the Automation name hash.
// Byte weights were measured with the Windows LHashValOfNameSysA API (LCIDs 1033 and 1041).
fn local_release_bucket(name: &str, code_page: u16) -> u32 {
    const EXTENDED_WEIGHTS: [u8; 128] = [
        0x7f, 0x7f, 0x82, 0x46, 0x84, 0x85, 0x86, 0x87, 0x7f, 0x89, 0x53, 0x8b, 0x8c, 0x7f, 0x7f, 0x7f,
        0x7f, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x96, 0x98, 0x99, 0x53, 0x9b, 0x8c, 0x7f, 0x7f, 0x55,
        0xa0, 0xa1, 0xa2, 0xa3, 0xa4, 0xa5, 0xa6, 0xa7, 0xa8, 0xa9, 0x41, 0xab, 0xac, 0x96, 0xae, 0xaf,
        0xb0, 0xb1, 0x32, 0x33, 0xb4, 0xb5, 0xb6, 0xb7, 0xb8, 0x31, 0x4f, 0xbb, 0xbc, 0xbd, 0xbe, 0xbf,
        0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x43, 0x45, 0x45, 0x45, 0x45, 0x49, 0x49, 0x49, 0x49,
        0x44, 0x4e, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0xd7, 0x4f, 0x55, 0x55, 0x55, 0x55, 0x55, 0xde, 0xdf,
        0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x41, 0x43, 0x45, 0x45, 0x45, 0x45, 0x49, 0x49, 0x49, 0x49,
        0x44, 0x4e, 0x4f, 0x4f, 0x4f, 0x4f, 0x4f, 0xf7, 0x4f, 0x55, 0x55, 0x55, 0x55, 0x55, 0xde, 0x55,
    ];
    let bytes = if name.is_ascii() {
        std::borrow::Cow::Borrowed(name.as_bytes())
    } else {
        codepage::to_encoding_no_replacement(code_page)
            .unwrap_or(encoding_rs::WINDOWS_1252).encode(name).0
    };
    let hash = bytes.iter().fold(0x0dea_dbee_u32, |hash, &ch| {
        let weight = match ch.to_ascii_uppercase() {
            b'W' => b'V',
            b'Y' => b'U',
            other @ 128..=255 => EXTENDED_WEIGHTS[usize::from(other - 128)],
            other => other,
        };
        hash.wrapping_mul(37).wrapping_add(u32::from(weight))
    });
    (hash % 65599) & 15
}

fn visit_locals<'a, E>(
    statements: &'a [Statement],
    visit: &mut impl FnMut(&'a Declaration, bool, SourceRange) -> Result<(), E>,
) -> Result<(), E> {
    visit_statements(statements, &mut |statement| {
        if let Instruction::Declare {
            variables,
            persistent,
        } = &statement.kind
        {
            for declaration in variables {
                visit(declaration, *persistent, statement.range)?;
            }
        }
        Ok(())
    })
}

fn visit_statements<'a, E>(
    statements: &'a [Statement],
    visit: &mut impl FnMut(&'a Statement) -> Result<(), E>,
) -> Result<(), E> {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for statement in statements {
        visit(statement)?;
        match &statement.kind {
            Instruction::Branch { arms, otherwise } => {
                for arm in arms {
                    visit_statements(&arm.body, visit)?;
                }
                visit_statements(otherwise, visit)?;
            }
            Instruction::Select {
                cases, otherwise, ..
            } => {
                for case in cases {
                    visit_statements(&case.body, visit)?;
                }
                visit_statements(otherwise, visit)?;
            }
            Instruction::For { body, .. }
            | Instruction::ForEach { body, .. }
            | Instruction::Loop { body, .. }
            | Instruction::With { body, .. } => visit_statements(body, visit)?,
            _ => {}
        }
    }
    Ok(())
}
