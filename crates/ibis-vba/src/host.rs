// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! The application supplies the objects a VBA module may access.

use crate::Value;

/// An identifier in a single host's object table.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ObjectHandle(pub u64);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HostError {
    /// VBA Err.Number also carries signed Automation HRESULTs.
    pub number: i32,
    pub message: String,
}

impl HostError {
    pub fn new(number: impl Into<i32>, message: impl Into<String>) -> Self {
        Self {
            number: number.into(),
            message: message.into(),
        }
    }
}

/// A synchronous callback raised by the host after a VBA statement.
pub struct HostEvent {
    pub procedure: String,
    pub arguments: Vec<Value>,
    pub route: Option<u64>,
    pub context: Option<u64>,
}

/// The arguments of the standard VBA InputBox function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InputBoxRequest {
    pub prompt: String,
    /// An omitted title lets the host display its default title.
    pub title: Option<String>,
    pub default_text: String,
    pub x_pos_twips: Option<i32>,
    pub y_pos_twips: Option<i32>,
    /// HelpFile and Context are either both present or both omitted.
    pub help_file: Option<String>,
    pub help_context: Option<i32>,
}

/// The arguments of the standard VBA MsgBox function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MessageBoxRequest {
    pub prompt: String,
    /// The VbMsgBoxStyle flags supplied by the caller.
    pub style: i32,
    /// An omitted title lets the host display its default title.
    pub title: Option<String>,
    /// HelpFile and Context are either both present or both omitted.
    pub help_file: Option<String>,
    pub help_context: Option<i32>,
}

/// A button response from a standard VBA MsgBox dialog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(i32)]
pub enum MessageBoxResult {
    Ok = 1,
    Cancel = 2,
    Abort = 3,
    Retry = 4,
    Ignore = 5,
    Yes = 6,
    No = 7,
}

/// A host-provided reader whose position is measured in bytes.
pub trait SequentialFileReader: std::io::BufRead + std::io::Seek {}

impl<T: std::io::BufRead + std::io::Seek> SequentialFileReader for T {}

/// A host-provided sequential input stream and its byte length when opened.
pub struct SequentialInput {
    pub reader: Box<dyn SequentialFileReader>,
    pub length: u32,
}

/// Host names are passed in lowercase. A missing root or member returns None.
pub trait Host {
    /// Debug controls for this execution, when the host requested debugging.
    fn debugger(&mut self) -> Option<&mut dyn crate::Debugger> {
        None
    }

    /// Release host-owned project resources after a VBA End statement.
    fn end_project(&mut self) {}

    /// Open designer state for a newly loaded project form instance.
    fn load_project_form(&mut self, _instance: u64, _name: &str, _lifetime: &std::sync::Arc<()>) -> Result<(), HostError> {
        Ok(())
    }

    /// Discard designer state and invalidate its controls after Unload.
    fn unload_project_form(&mut self, _instance: u64) {}

    /// Read or invoke a member supplied by the form designer.
    fn project_form_member(
        &mut self, _instance: u64, _name: &str, _arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        Ok(None)
    }

    /// Write a property supplied by the form designer.
    fn set_project_form_member(
        &mut self, _instance: u64, _name: &str, _arguments: &[Value], _value: Value,
    ) -> Result<bool, HostError> {
        Ok(false)
    }

    /// Present a project's loaded form using the host's actual form window.
    fn show_project_form(&mut self, _instance: u64, _modal: bool) -> Result<(), HostError> {
        Err(HostError::new(5, "This host cannot display project UserForms"))
    }

    /// Query whether the form still has a visible window.
    fn project_form_visible(&self, _instance: u64) -> bool {
        false
    }

    /// Hosts with independent windows deliver Deactivate on a focus
    /// transfer to another form, not merely when the form is hidden.
    fn project_form_manages_focus(&self, _instance: u64) -> bool {
        false
    }

    /// A queued modeless window has not received its first activation yet.
    fn project_form_activation_pending(&self, _instance: u64) -> bool {
        false
    }

    /// Wait for one modal form action. True indicates a close-box request.
    /// Other actions may enqueue HostEvents or hide the form.
    fn wait_project_form_action(&mut self, _instance: u64) -> Result<bool, HostError> {
        Err(HostError::new(5, "This host cannot run a modal UserForm"))
    }

    /// Resolve a callback to its loaded form rather than a standard module.
    fn project_form_event(&self, _event: &HostEvent) -> Option<u64> {
        None
    }

    /// Invoke a declared native entry point and return its value and system error code.
    fn call_declared_procedure(
        &mut self, _library: &str, _entry: &str, _arguments: &mut [Value], _by_ref: &[bool],
    ) -> Result<(Value, i32), HostError> {
        Err(HostError::new(48, "This host does not provide the declared native library"))
    }

    /// Local days since 1899-12-30 and seconds elapsed since local midnight.
    /// Hosts may override the system clock for deterministic execution.
    fn local_clock(&self) -> (i32, f64) {
        crate::date::system_clock()
    }

    /// Startup argument text where the VBA host exposes the Command function.
    fn command_arguments(&self) -> Option<&str> {
        None
    }

    /// Regional locale used for linguistic VBA comparisons, as a BCP 47 tag.
    /// Hosts without an override use the system locale.
    fn comparison_locale(&self) -> Option<&str> {
        None
    }

    /// Apply the host's currency conventions to a rounded worksheet number.
    fn format_worksheet_currency(&self, number: &str) -> String {
        let locale = crate::collation::system_locale(self.comparison_locale());
        let regional = match self.comparison_locale() {
            Some(_) => crate::regional::Regional::from_locale(locale.as_ref()),
            None => crate::regional::Regional::from_system_locale(locale.as_ref()),
        };
        regional.format_worksheet_currency(number)
    }

    /// Regional settings for the worksheet host's International property.
    fn worksheet_international(&self, index: i32) -> Option<Value> {
        self.system_worksheet_international(index)
    }

    /// Whether the worksheet import can use the Taiwanese era calendar.
    fn supports_taiwanese_era_dates(&self) -> bool {
        crate::collation::system_locale(self.comparison_locale()).is_some_and(|locale| {
            locale.id.language.as_str() == "zh"
                && locale.id.region.is_some_and(|region| region.as_str() == "TW")
        })
    }

    /// Worksheet regional defaults before applying application-specific overrides.
    fn system_worksheet_international(&self, index: i32) -> Option<Value> {
        #[cfg(windows)]
        if self.comparison_locale().is_none()
            && let Some(value) = crate::regional::Regional::windows_worksheet_international(index)
        {
            return Some(value);
        }
        let locale = crate::collation::system_locale(self.comparison_locale());
        let regional = match self.comparison_locale() {
            Some(_) => crate::regional::Regional::from_locale(locale.as_ref()),
            None => crate::regional::Regional::from_system_locale(locale.as_ref()),
        };
        regional.worksheet_international(index)
    }

    /// Whether named date formats should use Windows Office conventions.
    fn windows_format_conventions(&self) -> bool {
        cfg!(windows)
    }

    /// Windows ANSI code page for byte-oriented character functions.
    fn ansi_code_page(&self) -> u16 {
        #[cfg(windows)]
        {
            // SAFETY: GetACP takes no arguments and only queries the system.
            unsafe { windows::Win32::Globalization::GetACP() as u16 }
        }
        #[cfg(not(windows))]
        {
            1252
        }
    }

    /// Ask the host for text. `None` means the user cancelled the dialog.
    fn input_box(&mut self, _request: InputBoxRequest) -> Result<Option<String>, HostError> {
        Err(HostError::new(
            5,
            "VBA InputBox is unavailable in this host",
        ))
    }

    /// Display a message and return the user's chosen button.
    fn message_box(&mut self, _request: MessageBoxRequest) -> Result<MessageBoxResult, HostError> {
        Err(HostError::new(5, "VBA MsgBox is unavailable in this host"))
    }

    /// Resolve an input path and open it with read-only access in the host environment.
    fn open_sequential_input(&mut self, _path: &str) -> Result<SequentialInput, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Read the modification timestamp of a file in the host's permitted scope.
    fn file_modified_time(&mut self, _path: &str) -> Result<std::time::SystemTime, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Read the VBA attribute flags for a path within the host's filesystem policy.
    fn file_attributes(&mut self, _path: &str) -> Result<i16, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// List the base names selected by a new VBA Dir search.
    fn matching_files(&mut self, _pattern: &str, _attributes: i32) -> Result<Vec<String>, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Create a new output file according to the host's filesystem permission.
    fn create_file_output(&mut self, _path: &str, _readable: bool) -> Result<std::fs::File, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Open a sequential output stream positioned at the end of an approved file.
    fn append_file_output(&mut self, _path: &str) -> Result<std::fs::File, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Publish a complete copy to an approved destination and return its byte count.
    fn copy_file(&mut self, _source: &str, _destination: &str, _limit: u32) -> Result<u32, HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// List the key names and text values in a VBA program settings section.
    fn program_settings(&mut self, _app: &str, _section: &str) -> Result<Vec<(String, String)>, HostError> {
        Ok(Vec::new())
    }

    /// Set a VBA program setting in the host's per-user storage.
    fn save_program_setting(&mut self, _app: &str, _section: &str, _key: &str, _value: &str) -> Result<(), HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// Delete one key or the entire section for the named VBA program.
    fn delete_program_settings(&mut self, _app: &str, _section: &str, _key: Option<&str>) -> Result<(), HostError> {
        Err(HostError::new(70, "Permission denied"))
    }

    /// A localized description for a built-in VBA error. User-supplied and
    /// Automation descriptions do not pass through this hook.
    fn builtin_error_description(&self, _number: i32) -> Option<&str> {
        None
    }

    /// Resolve a host method that invokes a parameterless Sub in a host-enabled project module.
    fn project_entry_for_member(
        &mut self,
        _object: ObjectHandle,
        _member: &str,
        _arguments: &[Value],
    ) -> Result<Option<&'static str>, HostError> {
        Ok(None)
    }

    /// Plan explicit Evaluate calls in postorder, without running a project
    /// while the host is borrowed. Only emit slots returned by resolve.
    /// None consumes a nested result, Some(Value::Missing) omits a parameter.
    fn evaluated_function_calls(
        &mut self,
        _receiver: Option<ObjectHandle>,
        _arguments: &[Value],
        _resolve: &mut dyn FnMut(&str) -> Option<usize>,
        _emit: &mut dyn FnMut(usize, Vec<Option<Value>>),
    ) -> Result<(), HostError> {
        Ok(())
    }

    /// An expression can interleave project calls and host operations. Both
    /// callbacks emit in postorder, with None consuming an earlier result.
    fn plan_evaluated_expression(
        &mut self,
        receiver: Option<ObjectHandle>,
        arguments: &[Value],
        resolve: &mut dyn FnMut(&str) -> Option<usize>,
        call: &mut dyn FnMut(usize, Vec<Option<Value>>),
        _operation: &mut dyn FnMut(&'static str, Vec<Option<Value>>),
    ) -> Result<(), HostError> {
        self.evaluated_function_calls(receiver, arguments, resolve, call)
    }

    fn evaluate_operation(
        &mut self,
        _receiver: Option<ObjectHandle>,
        _operator: &str,
        _arguments: &[Value],
    ) -> Result<Value, HostError> {
        Err(HostError::new(438, "Unknown worksheet expression operation"))
    }

    /// Whether this running session edited cells with automatic calculation.
    fn pending_project_calculation(&self) -> bool {
        false
    }

    /// Row-major execution must interleave native and project formulas.
    /// An empty list delegates the whole range to the ordinary host method.
    fn row_major_project_calculation(
        &mut self,
        _receiver: ObjectHandle,
        _functions: &[&str],
    ) -> Result<Vec<(ObjectHandle, String)>, HostError> {
        Ok(Vec::new())
    }

    /// None identifies an automatic request from the current macro.
    /// The host identifies candidate formulas,
    /// retaining ownership of the sheet and cell coordinates.
    fn project_calculation(
        &mut self,
        _receiver: Option<ObjectHandle>,
        _functions: &[&str],
    ) -> Result<Vec<(ObjectHandle, String)>, HostError> {
        Ok(Vec::new())
    }

    /// Identify the current formula within this pass for Application.Caller.
    fn select_project_cell(&mut self, _index: usize) {}

    /// Preserve nested host entry context around a resolved automatic macro.
    fn set_auto_macro_context(&mut self, _active: bool) -> bool { false }

    /// One result per candidate, including unresolved formulas. An empty
    /// batch cancels the outstanding calculation after an interpreter fault.
    /// Return the next group only after its input values are available.
    fn finish_project_calculation(
        &mut self,
        _results: Vec<Option<Value>>,
    ) -> Result<Vec<(ObjectHandle, String)>, HostError> {
        Ok(Vec::new())
    }

    /// Receiver for an unqualified Excel Run call.
    fn application_run_receiver(&self) -> Option<ObjectHandle> {
        None
    }

    /// Look for an otherwise unresolved macro in an installed workbook add-in.
    fn unresolved_project_call(
        &mut self, _qualifier: Option<&str>, _name: &str, _arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        Ok(None)
    }

    /// Resolve a workbook-local named macro and its first positional argument.
    fn named_project_call(
        &mut self,
        _object: ObjectHandle,
        _member: &str,
        _arguments: &[Value],
    ) -> Result<Option<(String, usize)>, HostError> {
        Ok(None)
    }

    /// Procedures raised by the most recent host mutation, in dispatch order.
    /// The runtime executes these before advancing the caller.
    fn take_pending_events(&mut self) -> Vec<HostEvent> {
        Vec::new()
    }

    /// Route a host callback through WithEvents subscribers of a COM-style object.
    fn event_connection_point<'a>(&self, _event: &'a HostEvent) -> Option<(ObjectHandle, &'a str)> {
        None
    }

    /// The writable argument index for a connection point, if its signature has one.
    fn writable_connection_argument(&self, _event: &HostEvent) -> Option<usize> {
        None
    }

    /// Copy back the final value of the writable connection point argument.
    fn finish_connection_argument(&mut self, _event: &HostEvent, _value: Value) {}

    /// Install host bindings for a callback. False suppresses the callback.
    fn enter_event(&mut self, _event: &HostEvent) -> bool {
        true
    }

    /// Handles the host state transition for an event, which may fail before a callback.
    fn prepare_event(&mut self, event: &HostEvent) -> Result<bool, HostError> {
        Ok(self.enter_event(event))
    }

    fn leave_event(&mut self, _event: &HostEvent) {}

    /// Release event argument state and apply any accepted changes after the callback.
    fn finish_event(&mut self, event: &HostEvent, _succeeded: bool) {
        self.leave_event(event);
    }

    /// Complete a loaded UserForm callback and apply the host action it allowed.
    fn finish_project_form_event(
        &mut self, event: &HostEvent, succeeded: bool,
    ) -> Result<(), HostError> {
        self.finish_event(event, succeeded);
        Ok(())
    }

    /// Whether the host exports a function at this library or standard-module qualifier.
    fn has_library_function(&self, _qualifier: &str, _module: Option<&str>, _name: &str) -> bool {
        false
    }

    /// Resolve a read-only value exported by a referenced host type library.
    /// Both names are normalized VBA identifiers.
    fn library_constant(&self, _library: &str, _name: &str) -> Option<Value> {
        None
    }

    /// Resolve a read-only enum value using its normalized library, type and member names.
    fn library_enum_constant(
        &self,
        _library: &str,
        _enumeration: &str,
        _name: &str,
    ) -> Option<Value> {
        None
    }

    /// A document code name provides both VBA members and the underlying host object's members.
    fn is_document_module(&self, _name: &str) -> bool {
        false
    }

    fn object_type(&self, _object: ObjectHandle) -> Option<&'static str> {
        None
    }

    /// Concrete name returned by TypeName, including workbook-defined designer classes.
    fn object_type_name(&self, object: ObjectHandle) -> Option<&str> {
        self.object_type(object)
    }

    /// Whether an object implements a type exposed by the host.
    fn object_supports_type(&self, object: ObjectHandle, class: &str) -> bool {
        self.object_type(object)
            .is_some_and(|actual| actual.eq_ignore_ascii_case(class))
    }

    /// Whether a member of a statically declared host class returns Variant.
    fn member_returns_variant(&self, _class: &str, _name: &str) -> bool {
        false
    }

    /// Automation type of a scalar result from an early-bound host member.
    fn member_result_vartype(&self, class: &str, name: &str) -> Option<i16> {
        self.member_returns_variant(class, name).then_some(12)
    }

    /// Declared class of an object returned by a global or member expression.
    fn object_result_class(
        &self,
        _receiver: Option<&str>,
        _name: &str,
        _indexed: bool,
    ) -> Option<&'static str> {
        None
    }

    /// Parameter names in declaration order for members that accept named arguments.
    fn member_parameters(&self, _object: ObjectHandle, _name: &str) -> &'static [&'static str] {
        &[]
    }

    /// Canonical name for a previously supported alternative argument name.
    fn member_parameter_alias(
        &self,
        _object: ObjectHandle,
        _member: &str,
        _argument: &str,
    ) -> Option<&'static str> {
        None
    }

    /// Ordered parameter names resolved from the object's runtime metadata.
    fn member_parameter_names(
        &self,
        _object: ObjectHandle,
        _name: &str,
    ) -> Result<Option<Vec<String>>, HostError> {
        Ok(None)
    }

    /// Parameter names in declaration order for globals that accept named arguments.
    fn global_parameters(&self, _name: &str) -> &'static [&'static str] {
        &[]
    }

    fn global(&mut self, _name: &str, _arguments: &[Value]) -> Result<Option<Value>, HostError> {
        Ok(None)
    }

    fn member(
        &mut self,
        _object: ObjectHandle,
        _name: &str,
        _arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        Ok(None)
    }

    /// Writable array parameters in positional order and their element VarType.
    fn array_reference_parameters(
        &self,
        _object: ObjectHandle,
        _name: &str,
        _argument_count: usize,
    ) -> Result<Vec<(usize, i16)>, HostError> {
        Ok(Vec::new())
    }

    /// Return one replacement per unique array; repeated indexes represent aliases.
    fn member_with_array_references(
        &mut self,
        _object: ObjectHandle,
        _name: &str,
        _arguments: &[Value],
        _references: &[Option<usize>],
        _arrays: &[&Value],
    ) -> Result<(Value, Vec<Value>), HostError> {
        Err(HostError::new(
            438,
            "Object does not support ByRef array arguments",
        ))
    }

    /// Writable argument positions, full Automation VarTypes and output-only flags.
    fn writable_parameters(
        &self,
        object: ObjectHandle,
        name: &str,
        count: usize,
    ) -> Result<Vec<(usize, i16, bool)>, HostError> {
        Ok(self
            .array_reference_parameters(object, name, count)?
            .into_iter()
            .map(|(index, element)| (index, 8192 | element, false))
            .collect())
    }

    /// Invoke with one backing slot per distinct caller variable, preserving aliases.
    fn member_with_references(
        &mut self,
        object: ObjectHandle,
        name: &str,
        arguments: &[Value],
        references: &[Option<usize>],
        values: &[&Value],
    ) -> Result<(Value, Vec<Value>), HostError> {
        self.member_with_array_references(object, name, arguments, references, values)
    }

    /// A snapshot of the items in the host collection's enumeration order.
    fn collection_items(&mut self, _object: ObjectHandle) -> Result<Option<Vec<Value>>, HostError> {
        Ok(None)
    }

    /// `For Each` is about to take `_item`, the `_index`th of what `collection_items` gave for `_object`; false when the collection no longer has that many.
    fn collection_item_is_next(&mut self, _object: ObjectHandle, _index: usize, _item: &Value) -> Result<bool, HostError> {
        Ok(true)
    }

    fn default_member(
        &mut self,
        _object: ObjectHandle,
        _arguments: &[Value],
    ) -> Result<Option<Value>, HostError> {
        Ok(None)
    }

    fn set_default_member(
        &mut self,
        _object: ObjectHandle,
        _arguments: &[Value],
        _value: Value,
    ) -> Result<(), HostError> {
        Err(HostError::new(
            438,
            "Object has no writable indexed default member",
        ))
    }

    /// A receiver class whose named property accepts the supplied object itself
    /// in a value assignment, before resolving the object's default member.
    fn object_setter_receiver_class(
        &self,
        _name: &str,
        _value: ObjectHandle,
    ) -> Option<&'static str> {
        None
    }

    /// Whether a direct `Set` assignment should reach this host's property
    /// setter, with the object reference left intact.
    fn handles_reference_member_assignment(&self, _object: ObjectHandle, _name: &str) -> bool {
        false
    }

    /// Whether Property Let binds the value to a VBA String before invoking the setter.
    fn member_takes_string(&self, _object: ObjectHandle, _name: &str) -> bool {
        false
    }

    /// Variant-backed properties can accept Null while still converting
    /// non-null scalar inputs using the caller's VBA locale.
    fn coerce_member_to_string(&self, object: ObjectHandle, name: &str, _value: &Value) -> bool {
        self.member_takes_string(object, name)
    }

    fn set_member(
        &mut self,
        _object: ObjectHandle,
        _name: &str,
        _arguments: &[Value],
        _value: Value,
    ) -> Result<(), HostError> {
        Err(HostError::new(438, "Object does not support this property"))
    }
}

pub(crate) struct NoHost;

impl Host for NoHost {}
