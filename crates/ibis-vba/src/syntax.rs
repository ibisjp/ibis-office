// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Procedural modules and expressions from MS-VBAL section 5.

mod project_constants;

pub use project_constants::{ConstantModule, ProjectConstants};

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;

use crate::source::input_function_name;
use crate::value::literal;
use crate::{SourceError, SourceRange, Token, TokenKind, Value, tokenize};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Type {
    Variant,
    Object,
    Class(String),
    Record(Arc<RecordType>),
    Byte,
    Integer,
    Long,
    LongLong,
    Single,
    Double,
    Currency,
    Date,
    Boolean,
    String,
    FixedString(usize),
    Array(Box<Type>, Vec<(i32, i32)>),
}

#[derive(Debug)]
pub(crate) struct RecordType {
    pub(crate) name: String,
    pub(crate) fields: Vec<(String, Type)>,
    depth: usize,
}

impl PartialEq for RecordType {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl Eq for RecordType {}

impl RecordType {
    pub(crate) fn field(&self, name: &str) -> Option<(usize, &Type)> {
        self.fields.iter().enumerate().find_map(|(index, (field, kind))| (field == name).then_some((index, kind)))
    }
}

impl Type {
    pub(crate) fn from_automation_code(code: i16) -> Option<Self> {
        Some(match code {
            2 => Type::Integer,
            3 => Type::Long,
            4 => Type::Single,
            5 => Type::Double,
            6 => Type::Currency,
            7 => Type::Date,
            8 => Type::String,
            9 => Type::Object,
            11 => Type::Boolean,
            12 => Type::Variant,
            17 => Type::Byte,
            20 => Type::LongLong,
            _ => return None,
        })
    }

    pub(crate) fn host_object(name: &str) -> Self {
        if name.eq_ignore_ascii_case("object") {
            Self::Object
        } else {
            Self::Class(name.into())
        }
    }


    pub(crate) const LONG_PTR: Self = if cfg!(target_pointer_width = "64") {
        Self::LongLong
    } else {
        Self::Long
    };

    pub(crate) fn identifier_suffix(name: &str) -> (&str, Option<Self>) {
        let kind = match name.as_bytes().last() {
            Some(b'%') => Self::Integer,
            Some(b'&') => Self::Long,
            Some(b'^') => Self::LongLong,
            Some(b'!') => Self::Single,
            Some(b'#') => Self::Double,
            Some(b'@') => Self::Currency,
            Some(b'$') => Self::String,
            _ => return (name, None),
        };
        (&name[..name.len() - 1], Some(kind))
    }

    pub(crate) fn matches_identifier_suffix(&self, suffix: &Self) -> bool {
        let element = self.element_type();
        element == suffix || matches!((element, suffix), (Self::FixedString(_), Self::String))
    }

    pub(crate) fn element_type(&self) -> &Self {
        match self {
            Self::Array(element, _) => element,
            kind => kind,
        }
    }
}

pub(crate) fn host_type(name: &str) -> Option<&str> {
    let (library, name) = name
        .split_once('.')
        .map_or((None, name), |(lib, name)| (Some(lib), name));
    match (library, name) {
        (None | Some("stdole"), "stdpicture" | "ipicturedisp" | "picture") => Some("picture"),
        (None | Some("vba"), "collection") => Some(name),
        (None | Some("vba"), "errobject") => Some("errobject"),
        (None | Some("office"), "documentproperties" | "documentproperty") => Some(name),
        (None | Some("office"), "fillformat" | "lineformat" | "colorformat") => Some(name),
        (Some("excel"), "page") => Some("excel.page"),
        (Some("excel"), "tab") => Some("excel.tab"),
        (Some("msforms"), "tab") => Some("msforms.tab"),
        (Some("msforms"), "page") => Some("msforms.page"),
        (
            None | Some("excel"),
            "range" | "application" | "worksheet" | "workbook" | "workbooks" | "addins" | "addin" | "worksheets" | "sheets" | "window" | "windows" | "areas" | "names"
            | "name" | "font" | "interior" | "border" | "borders" | "displayformat" | "formatconditions" | "formatcondition" | "top10" | "uniquevalues" | "aboveaverage"
            | "colorscale" | "colorscalecriteria" | "colorscalecriterion" | "formatcolor" | "databar" | "conditionvalue"
            | "iconsetcondition" | "iconcriteria" | "iconcriterion" | "iconsets" | "iconset" | "icon"
            | "validation" | "comment"
            | "comments" | "worksheetfunction" | "pagesetup" | "outline" | "cellformat" | "headerfooter" | "graphic"
            | "commentthreaded" | "commentsthreaded" | "author"
            | "chartobjects" | "chartobject" | "chart" | "charttitle" | "datatable" | "legend" | "series" | "points" | "point" | "chartformat" | "datalabels" | "datalabel"
            | "seriescollection" | "chartgroup" | "chartgroups" | "axes" | "axis" | "axistitle" | "gridlines" | "ticklabels"
            | "chartarea" | "plotarea" | "autofilter" | "filters" | "filter" | "hyperlink"
            | "sort" | "sortfields" | "sortfield"
            | "hyperlinks" | "listobject" | "listobjects" | "listcolumns" | "listcolumn"
            | "listrows" | "listrow" | "pivotlayout" | "pivottable" | "pivottables" | "pivotfield" | "pivotfields"
            | "pivotitem" | "pivotitems"
            | "pivotcache" | "pivotcaches" | "shape" | "shapes" | "shaperange" | "textframe" | "characters"
            | "protection" | "alloweditranges" | "alloweditrange",
        ) => Some(name),
        (
            None | Some("msforms"),
            "userform" | "control" | "controls" | "frame" | "label" | "image" | "commandbutton"
            | "textbox" | "checkbox" | "optionbutton" | "togglebutton" | "listbox" | "combobox"
            | "spinbutton" | "scrollbar" | "tabstrip" | "tabs" | "tab" | "multipage" | "pages"
            | "page" | "returnboolean" | "returninteger" | "returnsingle",
        ) => Some(name),
        _ => None,
    }
}

fn library_enum(name: &str) -> bool {
    let (library, name) = name
        .split_once('.')
        .map_or((None, name), |(library, name)| (Some(library), name));
    matches!(
        (library, name),
        (
            None | Some("excel"),
            "xlcalculation" | "xlcalculationstate" | "xlapplicationinternational"
                | "xltotalscalculation"
                | "xlenableselection"
                | "xlreferencestyle"
                | "xlreferencetype"
                | "xldirection"
                | "xldeleteshiftdirection"
                | "xlinsertshiftdirection"
                | "xlinsertformatorigin"
                | "xlsortorder"
                | "xlsortorientation"
                | "xlsortmethod"
                | "xlsorton"
                | "xlyesnoguess"
                | "xllistobjectsourcetype"
                | "xlpivotfieldorientation"
                | "xlpivottablesourcetype"
                | "xlpivottableversionlist"
                | "xlconsolidationfunction"
                | "xlformatconditiontype"
                | "xldatabaraxisposition"
                | "xldatabarfilltype"
                | "xliconset"
                | "xlicon"
                | "xlreadingorder"
                | "xlconditionvaluetypes"
                | "xlsortdataoption"
                | "xlsearchdirection"
                | "xlsearchorder"
                | "xlfindlookin"
                | "xllookat"
                | "xlspecialcellsvalue"
                | "xlcelltype"
                | "xldvtype"
                | "xldvalertstyle"
                | "xlformatconditionoperator"
                | "xlbordersindex"
                | "xlborderweight"
                | "constants"
                | "xlpattern"
                | "xllinestyle"
                | "xlthemecolor"
                | "xlunderlinestyle"
                | "xlcolorindex"
                | "xlpastetype"
                | "xlpastespecialoperation"
                | "xlcutcopymode"
                | "xlpageorientation"
                | "xlpagebreak"
                | "xlorientation"
                | "xllegendposition"
                | "xlplacement"
                | "xlrowcol"
                | "xldisplayblanksas"
                | "xlaxistype"
                | "xlaxisgroup"
                | "xlmarkerstyle"
                | "xlfileformat"
                | "xlaxiscrosses"
                | "xlscaletype"
                | "xlsummaryrow"
                | "xlsummarycolumn"
                | "xlcharttype"
                | "xlhalign"
                | "xlvalign"
                | "xlpapersize"
                | "xlautofilteroperator"
                | "xldynamicfiltercriteria"
                | "xlfilteraction"
                | "xlorder"
                | "xlprinterrors"
        ) | (
            None | Some("msforms"),
            "fmstyle"
                | "fmmatchentry"
                | "fmliststyle"
                | "fmmultiselect"
                | "fmorientation"
                | "fmtaborientation"
                | "fmtabstyle"
                | "fmtransitioneffect"
                | "fmpicturesizemode"
                | "fmpicturealignment"
                | "fmbackstyle"
                | "fmborderstyle"
                | "fmspecialeffect"
                | "fmbutton"
                | "fmshiftstate"
                | "fmscrollaction"
        ) | (
            None | Some("office"),
            "msoautoshapetype" | "msoshapetype" | "msoflipcmd" | "msozordercmd" | "msotextorientation" | "msofilltype" | "msolinedashstyle"
        ) | (
            None | Some("vba"),
            "formshowconstants"
                | "vbappwinstyle"
                | "vbfileattribute"
                | "vbqueryclose"
                | "vbvartype"
                | "vbcalltype"
                | "vbcalendar"
                | "vbcomparemethod"
                | "vbstrconv"
                | "vbtristate"
                | "vbdatetimeformat"
                | "vbdayofweek"
                | "vbfirstweekofyear"
                | "vbmsgboxstyle"
                | "vbmsgboxresult"
        )
    )
}

#[derive(Debug)]
pub(crate) struct Declaration {
    pub range: SourceRange,
    pub name: String,
    pub kind: Type,
    pub public: bool,
    pub constant: Option<Value>,
    pub auto_new: bool,
    pub with_events: bool,
}

#[derive(Debug)]
pub(crate) struct Parameter {
    pub declaration: Declaration,
    pub by_value: bool,
    pub default: Option<Value>,
}

#[derive(Debug)]
pub(crate) struct ExternalProcedure {
    pub library: String,
    pub entry: String,
}

#[derive(Debug)]
pub(crate) struct Procedure {
    pub name: String,
    pub external: Option<ExternalProcedure>,
    pub returns: Option<Type>,
    pub return_range: SourceRange,
    pub private: bool,
    pub default_member: bool,
    pub property: Option<PropertyKind>,
    pub parameters: Vec<Parameter>,
    pub param_array: Option<Declaration>,
    pub body: Vec<Statement>,
    pub numbered_lines: Vec<(usize, i32)>,
}

impl Procedure {
    pub(crate) fn matches_name(&self, name: &str) -> bool {
        let (base, kind) = Type::identifier_suffix(name);
        self.name.eq_ignore_ascii_case(base)
            && kind
                .as_ref()
                .is_none_or(|kind| self.returns.as_ref() == Some(kind))
    }

    pub(crate) fn matches_event_signature(&self, parameters: &[Parameter]) -> bool {
        self.external.is_none() && self.returns.is_none() && self.property.is_none() && self.param_array.is_none()
            && self.parameters.len() == parameters.len()
            && self.parameters.iter().zip(parameters).all(|(handler, event)| {
                handler.by_value == event.by_value
                    && handler.declaration.kind == event.declaration.kind
                    && handler.default.is_none()
            })
    }

}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PropertyKind {
    Get,
    Let,
    Set,
}

#[derive(Debug)]
pub(crate) struct Statement {
    pub range: SourceRange,
    pub selection_end: usize,
    pub kind: Instruction,
}

#[derive(Debug)]
pub(crate) enum PrintItem {
    Expression(Expression),
    Spaces(Expression),
    Tab(Option<Expression>),
    Comma,
    Semicolon,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum InputMode {
    Sequential,
    Output,
    Append,
    Binary,
    BinaryOutput,
    BinaryReadWrite,
    Random,
    RandomOutput,
    RandomReadWrite,
}

#[derive(Debug)]
pub(crate) enum Instruction {
    Declare {
        variables: Vec<Declaration>,
        persistent: bool,
    },
    Assign(Expression, Expression),
    AlignString {
        target: Expression,
        value: Expression,
        right: bool,
    },
    ReDim {
        preserve: bool,
        arrays: Vec<ResizeArray>,
    },
    Erase(Vec<Expression>),
    Randomize(Option<Expression>),
    Set(Expression, Expression),
    Evaluate(Expression),
    Print(Vec<PrintItem>),
    Assert(Expression),
    RaiseEvent(String, Vec<Expression>),
    OpenInput {
        path: Expression,
        number: Expression,
        mode: InputMode,
        record_length: Option<Expression>,
    },
    WriteOutput { number: Expression, values: Vec<Expression> },
    PrintOutput { number: Expression, items: Vec<PrintItem> },
    OutputWidth { number: Expression, width: Expression },
    PutOutput { number: Expression, position: Option<Expression>, source: Expression },
    GetInput {
        number: Expression,
        position: Option<Expression>,
        target: Expression,
    },
    CloseFiles(Vec<Expression>),
    SeekFile {
        number: Expression,
        position: Expression,
    },
    LineInput {
        number: Expression,
        target: Expression,
    },
    InputFields {
        number: Expression,
        targets: Vec<Expression>,
    },
    Invoke(String, Vec<Expression>),
    OnErrorResumeNext(bool),
    Error(Expression),
    OnErrorGoTo(String),
    ResumeNext,
    ResumeCurrent,
    ResumeAt(String),
    Label(String),
    GoTo(String),
    GoSub(String),
    ComputedBranch {
        selector: Expression,
        destinations: Vec<String>,
        subroutine: bool,
    },
    Return,
    Stop,
    EndProject,
    With {
        object: Expression,
        body: Vec<Statement>,
    },
    Branch {
        arms: Vec<BranchArm>,
        otherwise: Vec<Statement>,
    },
    Select {
        value: Expression,
        cases: Vec<CaseArm>,
        otherwise: Vec<Statement>,
    },
    ForEach {
        name: String,
        collection: Expression,
        body: Vec<Statement>,
    },
    For {
        name: String,
        start: Expression,
        end: Expression,
        step: Option<Expression>,
        body: Vec<Statement>,
        next_range: SourceRange,
    },
    Loop {
        condition: Option<LoopCondition>,
        body: Vec<Statement>,
        exit_do: bool,
    },
    ExitLoop(LoopKind),
    ExitProcedure,
}

#[derive(Debug)]
pub(crate) struct ResizeArray {
    pub target: Expression,
    pub bounds: Vec<(Option<Expression>, Expression)>,
    pub element: Option<Type>,
}

#[derive(Debug)]
pub(crate) struct BranchArm {
    pub range: SourceRange,
    pub test: Expression,
    pub body: Vec<Statement>,
}

#[derive(Debug)]
pub(crate) struct CaseArm {
    pub range: SourceRange,
    pub clauses: Vec<CaseClause>,
    pub body: Vec<Statement>,
}

#[derive(Debug)]
pub(crate) enum CaseClause {
    Comparison(Binary, Expression),
    Between(Expression, Expression),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum LoopKind {
    Do,
    For,
}

#[derive(Debug)]
pub(crate) struct LoopCondition {
    pub range: SourceRange,
    pub expression: Expression,
    pub until: bool,
    pub after_body: bool,
}

#[derive(Debug)]
pub(crate) enum Expression {
    Number(String),
    Date(f64),
    Text(String),
    Omitted,
    NamedArgument(String, Box<Expression>),
    Name(String),
    New(String),
    TypeOf(Box<Expression>, Type),
    WithObject,
    Group(Box<Expression>),
    Call(String, Vec<Expression>),
    Index(Box<Expression>, Vec<Expression>),
    Member {
        object: Box<Expression>,
        name: String,
        arguments: Vec<Expression>,
    },
    Unary(Unary, Box<Expression>),
    Binary(Binary, Box<Expression>, Box<Expression>),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Unary {
    Keep,
    Negate,
    Not,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Binary {
    Add,
    Subtract,
    Multiply,
    Divide,
    IntegerDivide,
    Mod,
    Power,
    Concat,
    Is,
    Like,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    Xor,
    Eqv,
    Imp,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub(crate) code: Rc<ModuleCode>,
    pub(crate) project_code_page: Option<u16>,
    pub(crate) designer_types: Rc<BTreeSet<String>>,
    pub(crate) user_form: bool,
}

impl Module {
    /// Mark this project component as a UserForm class with a default instance.
    pub fn as_user_form(mut self) -> Self {
        self.user_form = true;
        self
    }

    /// Check project-qualified object tests against linked declarations visible to the editor.
    pub fn validate_project_operands<'a>(
        &self,
        classes: impl Fn(&str) -> Option<&'a Module>,
        standards: impl Fn(&str) -> Option<&'a Module>,
    ) -> Result<(), SourceError> {
        self.validate_project_operands_with_members(classes, standards, std::iter::empty())
    }

    /// Check qualified and unqualified object tests within the same project.
    pub fn validate_project_operands_with_members<'a>(
        &self,
        classes: impl Fn(&str) -> Option<&'a Module>,
        standards: impl Fn(&str) -> Option<&'a Module>,
        project_modules: impl Iterator<Item = &'a Module> + Clone,
    ) -> Result<(), SourceError> {
        self.code.check_linked_type_of(
            |name| classes(name).map(|m| m.code.as_ref()),
            |name| standards(name).map(|m| m.code.as_ref()),
            project_modules.map(|module| module.code.as_ref()),
        )?;
        self.code.check_linked_interfaces(|name| classes(name).map(|m| m.code.as_ref()), false)?;
        self.code.check_linked_events(|name| classes(name).map(|m| m.code.as_ref()))
    }

    /// Set the encoding used by the project to store and bind identifiers.
    pub fn with_project_code_page(mut self, code_page: u16) -> Self {
        self.project_code_page = Some(code_page);
        self
    }

    /// Register project designer classes supplied by the host as existing objects.
    pub fn with_designer_types<'a>(mut self, names: impl Iterator<Item = &'a str>) -> Self {
        self.designer_types = Rc::new(names.map(str::to_lowercase).collect());
        self
    }
}

#[derive(Debug, Default)]
pub(crate) struct ModuleCode {
    pub(crate) name: Option<String>,
    pub(crate) predeclared_id: bool,
    pub(crate) private_module: bool,
    pub(crate) explicit: bool,
    pub(crate) compare_text: bool,
    pub(crate) array_base: i32,
    pub(crate) default_types: DefaultTypes,
    pub(crate) enums: BTreeMap<String, BTreeMap<String, Value>>,
    pub(crate) public_enums: BTreeSet<String>,
    records: BTreeMap<String, Arc<RecordType>>,
    public_records: BTreeSet<String>,
    pub(crate) declarations: Vec<Declaration>,
    pub(crate) procedures: Vec<Procedure>,
    pub(crate) events: BTreeMap<String, Vec<Parameter>>,
    pub(crate) implements: BTreeMap<String, SourceRange>,
    pub(crate) expression_classes: Vec<(String, SourceRange)>,
    external_type_of_operands: Vec<(TypeOfReceiver, TypeOfOperand)>,
}

impl ModuleCode {
    pub(crate) fn check_linked_type_of<'a>(
        &self,
        resolve_class: impl Fn(&str) -> Option<&'a Self>,
        resolve_standard: impl Fn(&str) -> Option<&'a Self>,
        project_modules: impl Iterator<Item = &'a Self> + Clone,
    ) -> Result<(), SourceError> {
        let class_owner =
            |name: &str| resolve_class(name).map(|module| TypeOfOwner::Module(module, true));
        for (receiver, operand) in &self.external_type_of_operands {
            let owner = match receiver {
                TypeOfReceiver::Class(name) => class_owner(name),
                TypeOfReceiver::Project => {
                    let root = operand.receiver.as_deref().unwrap_or(&operand.name);
                    let (name, _) = Type::identifier_suffix(root);
                    if let Some(module) = resolve_standard(name) {
                        if operand.receiver.is_none() || operand.receiver_indexed {
                            continue;
                        }
                        Some(TypeOfOwner::Module(module, true))
                    } else {
                        let indexed = if operand.receiver.is_some() {
                            operand.receiver_indexed
                        } else {
                            operand.indexed
                        };
                        // Option Private Module affects access from other projects.
                        // It does not hide public declarations from these modules.
                        let mut found = project_modules
                            .clone()
                            .filter(|module| !std::ptr::eq(self, *module))
                            .filter_map(|module| {
                                let (kind, is_constant) =
                                    declared_type_of_member(module, name, indexed, true);
                                let is_enum_member = !indexed
                                    && module.public_enums.iter().any(|enumeration| {
                                        module
                                            .enums
                                            .get(enumeration)
                                            .is_some_and(|members| members.contains_key(name))
                                    });
                                let is_readable_procedure =
                                    module.procedures.iter().any(|procedure| {
                                        !procedure.private
                                            && procedure.name == name
                                            && matches!(
                                                procedure.property,
                                                None | Some(PropertyKind::Get)
                                            )
                                    });
                                (kind.is_some() || is_enum_member || is_readable_procedure)
                                    .then_some((kind, is_constant || is_enum_member))
                            });
                        let first = found.next();
                        if found.next().is_some() {
                            return Err(SourceError {
                                range: operand.range,
                                message: format!("Ambiguous VBA project member: {name}"),
                            });
                        }
                        let Some((kind, constant)) = first else {
                            continue;
                        };
                        if operand.receiver.is_none() {
                            check_type_of_operand(kind, constant, operand.range)?;
                            continue;
                        }
                        match kind {
                            Some(Type::Class(class)) => class_owner(class),
                            Some(Type::Record(record)) => Some(TypeOfOwner::Record(record)),
                            _ => None,
                        }
                    }
                }
            };
            if let Some(owner) = owner
                && let TypeOfResolution::Known(kind, constant) =
                    resolve_type_of_members(owner, operand, class_owner)
            {
                check_type_of_operand(kind, constant, operand.range)?;
            }
        }
        Ok(())
    }

    pub(crate) fn check_linked_events<'a>(
        &self, resolve_class: impl Fn(&str) -> Option<&'a Self>,
    ) -> Result<(), SourceError> {
        for field in self.declarations.iter().filter(|field| field.with_events) {
            let Type::Class(class) = &field.kind else { continue };
            let Some(source) = resolve_class(class) else { continue };
            if source.events.is_empty() {
                return Err(SourceError {
                    range: field.range,
                    message: format!("The class {class} does not expose events"),
                });
            }
            for (name, parameters) in &source.events {
                let linked = format!("{}_{name}", field.name);
                if let Some(handler) = self.procedures.iter().find(|procedure| procedure.name == linked)
                    && !handler.matches_event_signature(parameters)
                {
                    return Err(SourceError {
                        range: handler.return_range,
                        message: format!("Event handler signature does not match: {linked}"),
                    });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn check_linked_interfaces<'a>(
        &self,
        resolve_class: impl Fn(&str) -> Option<&'a Self>,
        complete: bool,
    ) -> Result<(), SourceError> {
        for (name, &range) in &self.implements {
            let Some(contract) = resolve_class(name) else {
                if complete {
                    return Err(SourceError { range, message: format!("Unsupported or unknown VBA interface {name}") });
                }
                continue;
            };
            if std::ptr::eq(contract, self) {
                return Err(SourceError { range, message: format!("A class cannot implement itself: {name}") });
            }
            let unqualified = name.rsplit('.').next().unwrap_or(name);
            let overlaps = self.implements.keys().filter(|&other| other != name).any(|other| {
                let other = other.rsplit('.').next().unwrap_or(other);
                other == unqualified || other.strip_prefix(unqualified).is_some_and(|rest| rest.starts_with('_'))
            });
            if overlaps {
                return Err(SourceError { range, message: format!("Overlapping VBA interface prefix: {unqualified}_") });
            }
            let find = |member: &str, property| {
                let implementation = format!("{unqualified}_{member}");
                self.procedures.iter().find(|procedure| procedure.name == implementation && procedure.property == property)
            };
            for prototype in contract.procedures.iter().filter(|procedure| !procedure.private) {
                if prototype.name.contains('_') {
                    return Err(SourceError { range, message: format!("VBA interface member {name}.{} contains an underscore", prototype.name) });
                }
                if !find(&prototype.name, prototype.property).is_some_and(|implementation| {
                    implementation.returns == prototype.returns
                        && interface_parameters_match(
                            &implementation.parameters,
                            &prototype.parameters,
                            matches!(prototype.property, Some(PropertyKind::Let | PropertyKind::Set)),
                        )
                        && implementation.param_array.as_ref().map(|p| &p.kind)
                            == prototype.param_array.as_ref().map(|p| &p.kind)
                }) {
                    return Err(SourceError {
                        range,
                        message: format!("Missing or incompatible implementation of {name}.{}", prototype.name),
                    });
                }
            }
            for field in contract.declarations.iter().filter(|field| field.public && field.constant.is_none()) {
                if field.name.contains('_') {
                    return Err(SourceError { range, message: format!("VBA interface member {name}.{} contains an underscore", field.name) });
                }
                let getter_matches = find(&field.name, Some(PropertyKind::Get)).is_some_and(|procedure| {
                    procedure.returns.as_ref() == Some(&field.kind)
                        && procedure.parameters.is_empty() && procedure.param_array.is_none()
                });
                let setter_matches = |property| {
                    find(&field.name, Some(property)).is_some_and(|procedure| {
                        procedure.param_array.is_none()
                            && matches!(procedure.parameters.as_slice(), [parameter]
                                if parameter.declaration.kind == field.kind && parameter.default.is_none())
                    })
                };
                let is_object = matches!(field.kind, Type::Object | Type::Class(_));
                let set_matches = !(is_object || field.kind == Type::Variant) || setter_matches(PropertyKind::Set);
                let let_matches = is_object || setter_matches(PropertyKind::Let);
                if !getter_matches || !set_matches || !let_matches {
                    return Err(SourceError { range, message: format!("Missing or incompatible implementation of {name}.{}", field.name) });
                }
            }
        }
        Ok(())
    }

    pub(crate) fn default_member(&self) -> Option<&str> {
        self.procedures
            .iter()
            .find(|procedure| procedure.default_member)
            .map(|procedure| procedure.name.as_str())
    }

    pub(crate) fn default_getter(&self) -> Option<&Procedure> {
        let name = self.default_member()?;
        self.procedures.iter().find(|procedure| {
            procedure.name == name && !procedure.private && procedure.returns.is_some()
        })
    }
}

fn interface_parameters_match(
    implementation: &[Parameter],
    prototype: &[Parameter],
    setter: bool,
) -> bool {
    implementation.len() == prototype.len()
        && implementation.iter().zip(prototype).enumerate().all(|(index, (actual, expected))| {
            // The value parameter of a property assignment is always ByVal.
            (setter && index + 1 == prototype.len() || actual.by_value == expected.by_value)
                && actual.declaration.kind == expected.declaration.kind
                && actual.default == expected.default
        })
}

#[derive(Default, Debug)]
pub(crate) struct DefaultTypes {
    ranges: Vec<(char, char, Type)>,
    universal: Option<Type>,
}

impl DefaultTypes {
    pub(crate) fn for_name(&self, name: &str) -> Type {
        self.universal
            .as_ref()
            .or_else(|| {
                let initial = name.chars().next()?;
                self.ranges.iter().find_map(|(first, last, kind)| {
                    (*first <= initial && initial <= *last).then_some(kind)
                })
            })
            .cloned()
            .unwrap_or(Type::Variant)
    }
}

pub fn parse_module(source: &str) -> Result<Module, SourceError> {
    parse_module_with_constants(source, &[])
}

/// Parse a module with the signed 16-bit compilation constants of its VBA project.
pub fn parse_module_with_constants(
    source: &str,
    project_constants: &[(String, i16)],
) -> Result<Module, SourceError> {
    parse_module_with_enum_types(source, project_constants, &[])
}

/// Parse a module with the public Enum names of the enclosing VBA project.
pub fn parse_module_with_enum_types(
    source: &str,
    project_constants: &[(String, i16)],
    public_enums: &[String],
) -> Result<Module, SourceError> {
    parse_module_with_bindings(
        source,
        project_constants,
        public_enums,
        &ProjectConstants::default(),
    )
}

/// Parse a module in its project's compile-time constant namespace.
pub fn parse_module_with_bindings(
    source: &str,
    project_constants: &[(String, i16)],
    public_enums: &[String],
    constants: &ProjectConstants,
) -> Result<Module, SourceError> {
    let tokens = crate::conditional::preprocess(tokenize(source)?, project_constants)?;
    parser_with_bindings(tokens, public_enums, constants).module(false)
}

fn parser_with_bindings<'a>(
    tokens: Vec<Token<'a>>,
    public_enums: &[String],
    constants: &ProjectConstants,
) -> Parser<'a> {
    let enum_types = enum_headers(&tokens)
        .map(|(name, _, _)| name.to_lowercase())
        .chain(public_enums.iter().map(|name| name.to_lowercase()))
        .collect();
    let mut parser = Parser::new(tokens);
    parser.enum_types = enum_types;
    parser.project_constants = constants.clone();
    parser
}

/// Return public Enum declaration names and spans after conditional compilation.
pub fn public_enum_headers(
    source: &str,
    project_constants: &[(String, i16)],
) -> Result<Vec<(String, SourceRange)>, SourceError> {
    let tokens = crate::conditional::preprocess(tokenize(source)?, project_constants)?;
    Ok(enum_headers(&tokens)
        .filter(|&(_, _, public)| public)
        .map(|(name, range, _)| (name.to_lowercase(), range))
        .collect())
}

fn enum_headers<'a, 's>(
    tokens: &'a [Token<'s>],
) -> impl Iterator<Item = (&'s str, SourceRange, bool)> + 'a
where
    's: 'a,
{
    tokens
        .split(|token| {
            matches!(
                token.kind,
                TokenKind::EndLine | TokenKind::Punctuation(':') | TokenKind::EndFile
            )
        })
        .filter_map(|statement| {
            let (statement, public) = match statement {
                [
                    Token {
                        kind: TokenKind::Word(word),
                        ..
                    },
                    tail @ ..,
                ] if ["public", "private", "global"]
                    .iter()
                    .any(|scope| word.eq_ignore_ascii_case(scope)) =>
                {
                    (tail, !word.eq_ignore_ascii_case("private"))
                }
                _ => (statement, true),
            };
            let [keyword, name] = statement else {
                return None;
            };
            match (&keyword.kind, &name.kind) {
                (TokenKind::Word(keyword), TokenKind::Word(word))
                    if keyword.eq_ignore_ascii_case("enum") =>
                {
                    Some((*word, name.range, public))
                }
                _ => None,
            }
        })
}

pub(crate) fn standalone_expression<'a>(
    tokens: &[Token<'a>],
    end: &Token<'a>,
) -> Result<Expression, SourceError> {
    let mut tokens = tokens.to_vec();
    tokens.push(Token {
        kind: TokenKind::EndFile,
        range: end.range,
    });
    let mut parser = Parser::new(tokens);
    let expression = parser.expression(0, 0)?;
    if parser.token().kind != TokenKind::EndFile {
        return Err(parser.error("Unexpected token after VBA expression"));
    }
    Ok(expression)
}

enum ParserLoop {
    Do,
    For(String),
}

impl ParserLoop {
    fn kind(&self) -> LoopKind {
        match self {
            Self::Do => LoopKind::Do,
            Self::For(_) => LoopKind::For,
        }
    }
}

#[derive(Debug)]
enum TypeOfReceiver {
    Class(String),
    Project,
}

type TypeOfPath = Vec<(String, bool)>;

#[derive(Debug)]
struct TypeOfOperand {
    receiver: Option<String>,
    receiver_indexed: bool,
    intermediate: TypeOfPath,
    name: String,
    indexed: bool,
    range: SourceRange,
}

#[derive(Default)]
struct ProcedureOperands {
    type_of: Vec<TypeOfOperand>,
    suffixes: Vec<(String, Type, SourceRange)>,
}

struct Parser<'a> {
    tokens: Vec<Token<'a>>,
    offset: usize,
    block_depth: u8,
    array_base: Option<i32>,
    default_types: DefaultTypes,
    compare_text: bool,
    constant_locale: OnceCell<(crate::regional::Regional, crate::collation::TextCollator)>,
    module_constants: BTreeMap<String, ConstantValue>,
    project_constants: ProjectConstants,
    enums: BTreeMap<String, BTreeMap<String, Value>>,
    public_enums: BTreeSet<String>,
    enum_types: BTreeSet<String>,
    record_types: BTreeMap<String, Arc<RecordType>>,
    public_records: BTreeSet<String>,
    local_constants: Option<BTreeMap<String, ConstantValue>>,
    with_paths: Vec<Option<TypeOfPath>>,
    operands: ProcedureOperands,
    expression_classes: Vec<(String, SourceRange)>,
    loops: Vec<ParserLoop>,
    procedure_end: &'static str,
    static_procedure: bool,
    any_parameter_type: bool,
}

/// Return the number of tokens in a leading VBA label, excluding its optional colon.
pub fn line_label_prefix(tokens: &[Token<'_>]) -> usize {
    let Some(first) = tokens.first() else {
        return 0;
    };
    let candidate = matches!(first.kind, TokenKind::Number(_) | TokenKind::Operator("&"))
        || matches!(first.kind, TokenKind::Word(_))
            && tokens
                .get(1)
                .is_some_and(|token| token.kind == TokenKind::Punctuation(':'));
    if !candidate {
        return 0;
    }
    let mut parser = Parser::new(tokens[..tokens.len().min(3)].to_vec());
    if !matches!(parser.line_label(), Ok(Some(_))) {
        return 0;
    }
    parser.offset - usize::from(tokens[parser.offset - 1].kind == TokenKind::Punctuation(':'))
}

impl<'a> Parser<'a> {
    fn new(tokens: Vec<Token<'a>>) -> Self {
        Self {
            tokens,
            offset: 0,
            block_depth: 0,
            array_base: None,
            default_types: DefaultTypes::default(),
            compare_text: false,
            constant_locale: OnceCell::new(),
            module_constants: BTreeMap::new(),
            project_constants: ProjectConstants::default(),
            enums: BTreeMap::new(),
            public_enums: BTreeSet::new(),
            enum_types: BTreeSet::new(),
            record_types: BTreeMap::new(),
            public_records: BTreeSet::new(),
            local_constants: None,
            with_paths: Vec::new(),
            operands: ProcedureOperands::default(),
            expression_classes: Vec::new(),
            loops: Vec::new(),
            procedure_end: "Sub",
            static_procedure: false,
            any_parameter_type: false,
        }
    }

    fn token(&self) -> &Token<'a> {
        &self.tokens[self.offset.min(self.tokens.len() - 1)]
    }

    fn error(&self, message: impl Into<String>) -> SourceError {
        SourceError {
            range: self.token().range,
            message: message.into(),
        }
    }

    fn word_is(&self, name: &str) -> bool {
        matches!(self.token().kind, TokenKind::Word(word) if word.eq_ignore_ascii_case(name))
    }

    fn eat_word(&mut self, name: &str) -> bool {
        if self.word_is(name) {
            self.offset += 1;
            true
        } else {
            false
        }
    }

    fn word(&mut self, expected: &str) -> Result<(), SourceError> {
        self.eat_word(expected)
            .then_some(())
            .ok_or_else(|| self.error(format!("Expected {expected}")))
    }

    fn eat_punctuation(&mut self, value: char) -> bool {
        if self.token().kind == TokenKind::Punctuation(value) {
            self.offset += 1;
            true
        } else {
            false
        }
    }

    fn punctuation(&mut self, value: char) -> Result<(), SourceError> {
        self.eat_punctuation(value)
            .then_some(())
            .ok_or_else(|| self.error(format!("Expected {value}")))
    }

    fn eat_operator(&mut self, value: &str) -> bool {
        if self.token().kind == TokenKind::Operator(value) {
            self.offset += 1;
            true
        } else {
            false
        }
    }

    fn name(&mut self) -> Result<String, SourceError> {
        let TokenKind::Word(name) = self.token().kind else {
            return Err(self.error("Expected a VBA identifier"));
        };
        let name = name.to_lowercase();
        self.offset += 1;
        Ok(name)
    }

    fn name_with_type_character(&mut self) -> Result<String, SourceError> {
        let range = self.token().range;
        let mut name = self.name()?;
        if self.token().range.start == range.end
            && let TokenKind::Operator(suffix @ ("&" | "^")) = self.token().kind
        {
            name.push_str(suffix);
            self.offset += 1;
        }
        if cfg!(not(target_pointer_width = "64"))
            && Type::identifier_suffix(&name).1 == Some(Type::LongLong)
        {
            return Err(SourceError {
                range,
                message: "LongLong requires 64-bit VBA".into(),
            });
        }
        Ok(name)
    }

    fn referenced_name(&mut self) -> Result<String, SourceError> {
        let range = self.token().range;
        let name = self.name()?;
        if self.local_constants.is_some()
            && let (base, Some(kind)) = Type::identifier_suffix(&name)
        {
            self.operands.suffixes.push((base.to_owned(), kind, range));
        }
        Ok(name)
    }

    fn declared_name(&mut self) -> Result<(String, Option<Type>), SourceError> {
        let mut name = self.name_with_type_character()?;
        let (base, kind) = Type::identifier_suffix(&name);
        name.truncate(base.len());
        Ok((name, kind))
    }

    fn separator(&self) -> bool {
        matches!(
            self.token().kind,
            TokenKind::EndLine | TokenKind::Punctuation(':')
        )
    }

    fn skip_separators(&mut self) {
        while self.separator() {
            self.offset += 1;
        }
    }

    fn end_statement(&mut self) -> Result<(), SourceError> {
        if self.separator() || self.token().kind == TokenKind::EndFile {
            self.skip_separators();
            Ok(())
        } else {
            Err(self.error("Expected end of statement"))
        }
    }

    fn module(mut self, declarations_only: bool) -> Result<Module, SourceError> {
        let mut compare_seen = false;
        let mut procedure_operands = Vec::new();
        let mut module = ModuleCode {
            name: None,
            predeclared_id: false,
            private_module: false,
            explicit: false,
            compare_text: false,
            array_base: 0,
            default_types: DefaultTypes::default(),
            enums: BTreeMap::new(),
            public_enums: BTreeSet::new(),
            records: BTreeMap::new(),
            public_records: BTreeSet::new(),
            declarations: Vec::new(),
            procedures: Vec::new(),
            events: BTreeMap::new(),
            implements: BTreeMap::new(),
            expression_classes: Vec::new(),
            external_type_of_operands: Vec::new(),
        };
        self.skip_separators();
        while self.token().kind != TokenKind::EndFile {
            if self.eat_word("Attribute") {
                let attribute = self.name()?;
                if !self.eat_operator("=") {
                    return Err(self.error("Expected = in a VBA module attribute"));
                }
                let value = &self.token().kind;
                let valid = match attribute.as_str() {
                    "vb_name" | "vb_description" | "vb_base" | "vb_control" => {
                        matches!(value, TokenKind::Text(_))
                    }
                    "vb_globalnamespace" | "vb_creatable" | "vb_predeclaredid" | "vb_exposed"
                    | "vb_templatederived" | "vb_customizable" => {
                        matches!(value, TokenKind::Word(word)
                        if word.eq_ignore_ascii_case("True") || word.eq_ignore_ascii_case("False"))
                    }
                    _ => false,
                };
                if !valid {
                    return Err(self.error(format!(
                        "Unsupported or invalid VBA module attribute {attribute}"
                    )));
                }
                match (attribute.as_str(), value) {
                    ("vb_name", TokenKind::Text(name)) => module.name = Some(name.clone()),
                    ("vb_predeclaredid", TokenKind::Word(value)) => {
                        module.predeclared_id = value.eq_ignore_ascii_case("true");
                    }
                    _ => {}
                }
                self.offset += 1;
                self.end_statement()?;
            } else if self.eat_word("Option") {
                if !module.procedures.is_empty() || !module.declarations.is_empty() || !module.events.is_empty() {
                    return Err(self.error("VBA Options must precede declarations"));
                }
                if self.eat_word("Private") {
                    self.word("Module")?;
                    if module.private_module {
                        return Err(self.error("Duplicate Option Private Module"));
                    }
                    module.private_module = true;
                } else if self.eat_word("Compare") {
                    if compare_seen {
                        return Err(self.error("Duplicate Option Compare"));
                    }
                    self.compare_text = self.eat_word("Text");
                    if !self.compare_text {
                        self.word("Binary")?;
                    }
                    compare_seen = true;
                } else if self.eat_word("Base") {
                    if self.array_base.is_some() {
                        return Err(self.error("Duplicate Option Base"));
                    }
                    let base = match self.token().kind {
                        TokenKind::Number("0") => 0,
                        TokenKind::Number("1") => 1,
                        _ => return Err(self.error("Option Base must be 0 or 1")),
                    };
                    self.offset += 1;
                    self.array_base = Some(base);
                    module.array_base = base;
                } else {
                    if module.explicit {
                        return Err(self.error("Duplicate Option Explicit"));
                    }
                    self.word("Explicit")?;
                    module.explicit = true;
                }
                self.end_statement()?;
            } else if let Some(kind) = self.default_type_keyword()? {
                if !module.declarations.is_empty()
                    || !self.enums.is_empty()
                    || !module.procedures.is_empty()
                {
                    return Err(self.error("DefType statements must precede declarations"));
                }
                self.offset += 1;
                self.default_type_ranges(kind)?;
                self.end_statement()?;
            } else {
                let global = self.eat_word("Global");
                let public = global || self.eat_word("Public");
                let private = !public && self.eat_word("Private");
                let static_procedure = self.eat_word("Static");
                let declare = self.eat_word("Declare");
                if declare || self.word_is("Sub") || self.word_is("Function") || self.word_is("Property") {
                    if declarations_only && !declare {
                        break;
                    }
                    if global {
                        return Err(self.error("Global cannot precede a procedure"));
                    }
                    if declare && (static_procedure || module.procedures.iter().any(|prior| prior.external.is_none())) {
                        return Err(self.error("Declare statements must precede procedure bodies"));
                    }
                    self.static_procedure = static_procedure;
                    let range = self.token().range;
                    let procedure = self.procedure(private, &module.declarations, declare)?;
                    self.static_procedure = false;
                    if module.procedures.iter().any(|prior| {
                        prior.name == procedure.name
                            && (prior.property.is_none()
                                || procedure.property.is_none()
                                || prior.property == procedure.property)
                    }) {
                        return Err(self.error(format!("Duplicate procedure {}", procedure.name)));
                    }
                    if procedure.default_member
                        && module
                            .procedures
                            .iter()
                            .any(|prior| prior.default_member && prior.name != procedure.name)
                    {
                        return Err(SourceError {
                            range,
                            message: "A VBA class can have only one default member".into(),
                        });
                    }
                    if module.procedures.iter().any(|prior| {
                        prior.name == procedure.name
                            && !matching_property_signatures(prior, &procedure)
                    }) {
                        return Err(SourceError {
                            range,
                            message: format!(
                                "Inconsistent property declarations for {}",
                                procedure.name
                            ),
                        });
                    }
                    procedure_operands.push(std::mem::take(&mut self.operands));
                    module.procedures.push(procedure);
                } else if static_procedure {
                    return Err(
                        self.error("Static must precede Sub, Function or Property at module level")
                    );
                } else if self.eat_word("Enum") {
                    if module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Module declarations must precede procedures"));
                    }
                    self.enumeration(!private)?;
                } else if self.eat_word("Type") {
                    if module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Module declarations must precede procedures"));
                    }
                    self.record_declaration(!private)?;
                } else if self.eat_word("Implements") {
                    if public || private || module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Implements must precede the class procedures"));
                    }
                    let range = self.token().range;
                    let Type::Class(interface) = self.type_spec()? else {
                        return Err(SourceError { range, message: "Implements requires a named interface".into() });
                    };
                    if module.implements.insert(interface.clone(), range).is_some() {
                        return Err(SourceError { range, message: format!("Duplicate Implements {interface}") });
                    }
                    self.end_statement()?;
                } else if self.eat_word("Event") {
                    if private || global || module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Event declarations must be public and precede procedures"));
                    }
                    let name = self.event_name()?;
                    if module.events.contains_key(&name) {
                        return Err(self.error(format!("Duplicate VBA event {name}")));
                    }
                    let parameters = self.event_parameters()?;
                    self.end_statement()?;
                    module.events.insert(name, parameters);
                } else if self.eat_word("Const") {
                    if module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Module declarations must precede procedures"));
                    }
                    module.declarations.extend(self.constants(public)?);
                    self.end_statement()?;
                } else if self.eat_word("Dim") || public || private {
                    if module.procedures.iter().any(|procedure| procedure.external.is_none()) {
                        return Err(self.error("Module declarations must precede procedures"));
                    }
                    let with_events = self.eat_word("WithEvents");
                    let mut declarations = self.declarations()?;
                    for declaration in &mut declarations {
                        if with_events && (global || declaration.auto_new || !matches!(declaration.kind, Type::Class(_))) {
                            return Err(SourceError {
                                range: declaration.range,
                                message: "WithEvents requires an explicitly typed object variable without As New".into(),
                            });
                        }
                        declaration.public = public;
                        declaration.with_events = with_events;
                    }
                    module.declarations.extend(declarations);
                    self.end_statement()?;
                } else {
                    return Err(self.error("Expected a module declaration, Sub or Function"));
                }
            }
        }
        if !self.enums.is_empty() && !module.declarations.is_empty() {
            let enum_members: BTreeSet<_> = self
                .enums
                .values()
                .flat_map(|members| members.keys())
                .collect();
            if let Some(declaration) = module
                .declarations
                .iter()
                .find(|declaration| enum_members.contains(&declaration.name))
            {
                return Err(SourceError {
                    range: declaration.range,
                    message: format!("Ambiguous name detected: {}", declaration.name),
                });
            }
        }
        if let Some(declaration) = module.declarations.iter().find(|declaration| {
            module.procedures.iter().any(|procedure| procedure.external.is_some()
                && procedure.name == declaration.name)
        }) {
            return Err(SourceError {
                range: declaration.range,
                message: format!("Ambiguous name detected: {}", declaration.name),
            });
        }
        let mut external_operands = Vec::new();
        for procedure in &module.procedures {
            validate_event_calls(&procedure.body, &module.events)?;
        }
        for (procedure, operands) in module.procedures.iter().zip(procedure_operands) {
            validate_procedure_bindings(
                procedure,
                &module,
                &self.default_types,
                operands,
                &mut external_operands,
                &|name| {
                    Ok(enum_member(&self.enums, name).is_some()
                        || crate::value::builtin_constant(name).is_some()
                        || self.project_constants.lookup(name)?.is_some())
                },
            )?;
        }
        module.external_type_of_operands = external_operands;
        module.expression_classes = self.expression_classes;
        module.default_types = self.default_types;
        module.compare_text = self.compare_text;
        module.enums = self.enums;
        module.public_enums = self.public_enums;
        module.records = self.record_types;
        module.public_records = self.public_records;
        Ok(Module {
            code: Rc::new(module),
            project_code_page: None,
            designer_types: Rc::default(),
            user_form: false,
        })
    }

    fn default_type_keyword(&self) -> Result<Option<Type>, SourceError> {
        let TokenKind::Word(keyword) = self.token().kind else {
            return Ok(None);
        };
        Ok(Some(match keyword.to_ascii_lowercase().as_str() {
            "defbool" => Type::Boolean,
            "defbyte" => Type::Byte,
            "defint" => Type::Integer,
            "deflng" => Type::Long,
            "deflnglng" if cfg!(target_pointer_width = "64") => Type::LongLong,
            "deflnglng" => return Err(self.error("DefLngLng requires a 64-bit VBA host")),
            "deflngptr" => Type::LONG_PTR,
            "defcur" => Type::Currency,
            "defsng" => Type::Single,
            "defdbl" => Type::Double,
            "defdate" => Type::Date,
            "defstr" => Type::String,
            "defobj" => Type::Object,
            "defvar" => Type::Variant,
            "defdec" => return Err(self.error("Decimal is only available as a Variant subtype")),
            _ => return Ok(None),
        }))
    }

    fn default_type_ranges(&mut self, kind: Type) -> Result<(), SourceError> {
        loop {
            let first = self.default_type_letter()?;
            let last = if self.eat_operator("-") {
                self.default_type_letter()?
            } else {
                first
            };
            let universal = (first, last) == ('a', 'z');
            let (first, last) = (first.min(last), first.max(last));
            if self.default_types.universal.is_some()
                || self
                    .default_types
                    .ranges
                    .iter()
                    .any(|(start, end, _)| universal || (first <= *end && *start <= last))
            {
                return Err(self.error("Overlapping DefType letter ranges"));
            }
            if universal {
                self.default_types.universal = Some(kind.clone());
            } else {
                self.default_types.ranges.push((first, last, kind.clone()));
            }
            if !self.eat_punctuation(',') {
                return Ok(());
            }
        }
    }

    fn default_type_letter(&mut self) -> Result<char, SourceError> {
        let range = self.token().range;
        let name = self.name()?;
        let mut letters = name.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) if letter.is_alphabetic() => Ok(letter),
            _ => Err(SourceError {
                range,
                message: "DefType requires a single letter at each range endpoint".into(),
            }),
        }
    }

    fn procedure(
        &mut self,
        private: bool,
        module_declarations: &[Declaration],
        declare: bool,
    ) -> Result<Procedure, SourceError> {
        if declare && !self.eat_word("PtrSafe") && cfg!(target_pointer_width = "64") {
            return Err(self.error("Declare requires PtrSafe on a 64-bit VBA host"));
        }
        if declare && !self.word_is("Sub") && !self.word_is("Function") {
            return Err(self.error("Declare requires Sub or Function"));
        }
        let property = if self.eat_word("Property") {
            Some(if self.eat_word("Get") {
                PropertyKind::Get
            } else if self.eat_word("Let") {
                PropertyKind::Let
            } else {
                self.word("Set")?;
                PropertyKind::Set
            })
        } else {
            None
        };
        let ending = if property.is_some() {
            "Property"
        } else if self.eat_word("Function") {
            "Function"
        } else {
            self.word("Sub")?;
            "Sub"
        };
        let name_range = self.token().range;
        let original_name = if let TokenKind::Word(name) = self.token().kind { Some(name) } else { None };
        let (name, suffix_type) = self.declared_name()?;
        let external = if declare {
            self.word("Lib")?;
            let library = self.external_name()?;
            let entry = if self.eat_word("Alias") {
                self.external_name()?
            } else {
                let original_name = original_name.unwrap_or(&name);
                Type::identifier_suffix(original_name).0.to_owned()
            };
            Some(ExternalProcedure { library, entry })
        } else {
            None
        };
        if module_declarations
            .iter()
            .any(|declaration| declaration.name == name)
            || property.is_some()
                && self
                    .enums
                    .values()
                    .any(|members| members.contains_key(&name))
        {
            return Err(SourceError {
                range: name_range,
                message: format!("Ambiguous name detected: {name}"),
            });
        }
        let has_result = ending == "Function" || property == Some(PropertyKind::Get);
        if suffix_type.is_some() && !has_result {
            return Err(self.error("A type-declaration character requires a procedure result"));
        }
        let mut parameters: Vec<Parameter> = Vec::new();
        let mut param_array = None;
        let has_setter_value = matches!(property, Some(PropertyKind::Let | PropertyKind::Set));
        if self.eat_punctuation('(') && !self.eat_punctuation(')') {
            loop {
                if self.eat_word("ParamArray") {
                    if param_array.is_some()
                        || parameters
                            .iter()
                            .any(|parameter| parameter.default.is_some())
                    {
                        return Err(
                            self.error("ParamArray is incompatible with these formal parameters")
                        );
                    }
                    let declaration = self.declaration(false, false)?;
                    if !matches!(&declaration.kind, Type::Array(element, bounds) if **element == Type::Variant && bounds.is_empty())
                    {
                        return Err(
                            self.error("ParamArray must be declared as a dynamic Variant array")
                        );
                    }
                    param_array = Some(declaration);
                    if has_setter_value {
                        self.punctuation(',')?;
                        continue;
                    }
                    self.punctuation(')')?;
                    break;
                }
                let optional_first = self.eat_word("Optional");
                let by_value = self.eat_word("ByVal");
                let has_mechanism = by_value || self.eat_word("ByRef");
                let optional = optional_first || has_mechanism && self.eat_word("Optional");
                self.any_parameter_type = declare;
                let declaration = self.declaration_with_type_source(false, true);
                self.any_parameter_type = false;
                let (declaration, inferred_type) = declaration?;
                if matches!(declaration.kind, Type::FixedString(_)) {
                    return Err(self.error("Fixed-length strings cannot be formal parameters"));
                }
                if let Type::Array(_, bounds) = &declaration.kind {
                    if by_value {
                        return Err(self.error("Array parameters must be passed ByRef"));
                    }
                    if !bounds.is_empty() {
                        return Err(self.error("Array parameters cannot specify bounds"));
                    }
                }
                let default = if optional {
                    if self.eat_operator("=") {
                        let expression = self.expression(0, 0)?;
                        let value = self
                            .constant_value(&expression, true)
                            .map_err(|message| self.error(message))?;
                        Some(
                            value
                                .convert(&declaration.kind)
                                .map_err(|(_, message)| self.error(message))?,
                        )
                    } else if declaration.kind == Type::Variant {
                        Some(Value::Missing)
                    } else if inferred_type {
                        return Err(SourceError {
                            range: declaration.range,
                            message: "An Optional parameter typed by DefType needs a default"
                                .into(),
                        });
                    } else {
                        Some(Value::default_for(&declaration.kind))
                    }
                } else {
                    if self.token().kind == TokenKind::Operator("=") {
                        return Err(self.error("Only Optional parameters can have defaults"));
                    }
                    None
                };
                parameters.push(Parameter {
                    declaration,
                    by_value,
                    default,
                });
                if param_array.is_some() {
                    self.punctuation(')')?;
                    break;
                }
                if self.eat_punctuation(')') {
                    break;
                }
                self.punctuation(',')?;
            }
        }
        if has_setter_value && parameters.is_empty() {
            return Err(self.error("A property setter needs a value parameter"));
        }
        let mut parameter_names = BTreeSet::new();
        if has_result {
            parameter_names.insert(name.as_str());
        }
        for parameter in parameters
            .iter()
            .map(|parameter| &parameter.declaration)
            .chain(&param_array)
        {
            if !parameter_names.insert(parameter.name.as_str()) {
                return Err(SourceError {
                    range: parameter.range,
                    message: format!("Duplicate parameter {}", parameter.name),
                });
            }
        }
        let positional_count = parameters.len() - usize::from(has_setter_value);
        if parameters[..positional_count]
            .windows(2)
            .any(|pair| pair[0].default.is_some() && pair[1].default.is_none())
            || (has_setter_value && parameters[positional_count].default.is_some())
        {
            return Err(self.error("Required parameters must precede Optional parameters"));
        }
        if property == Some(PropertyKind::Set)
            && parameters.last().is_some_and(|p| {
                !matches!(
                    p.declaration.kind,
                    Type::Variant | Type::Object | Type::Class(_)
                )
            })
        {
            return Err(self.error("The Property Set value must accept an object reference"));
        }
        let mut return_range = self.token().range;
        let returns = if has_result {
            let kind = if self.eat_word("As") {
                if suffix_type.is_some() {
                    return Err(self.error("A type-declaration character cannot accompany As"));
                }
                self.type_spec()?
            } else {
                suffix_type.unwrap_or_else(|| self.default_types.for_name(&name))
            };
            if matches!(kind, Type::FixedString(_)) {
                return Err(self.error("A procedure cannot return a fixed-length string"));
            }
            if self.eat_punctuation('(') {
                self.punctuation(')')?;
                Some(Type::Array(Box::new(kind), Vec::new()))
            } else {
                Some(kind)
            }
        } else {
            None
        };
        if returns.is_some() {
            return_range.end = self.tokens[self.offset - 1].range.end.max(return_range.end);
        }
        if declare {
            self.end_statement()?;
            return Ok(Procedure {
                name, external, returns, return_range, private, default_member: false,
                property, parameters, param_array, body: Vec::new(), numbered_lines: Vec::new(),
            });
        }
        let static_range = self.token().range;
        if self.eat_word("Static") {
            if self.static_procedure {
                return Err(SourceError {
                    range: static_range,
                    message: "A VBA procedure can specify Static only once".into(),
                });
            }
            self.static_procedure = true;
        }
        self.end_statement()?;
        let mut user_mem_id = None;
        while self.eat_word("Attribute") {
            let attribute_name = self.name()?;
            if attribute_name != name {
                return Err(self.error("A VBA member attribute must name its procedure"));
            }
            self.punctuation('.')?;
            let attribute = self.name()?;
            if !self.eat_operator("=") {
                return Err(self.error("Expected = in a VBA member attribute"));
            }
            match attribute.as_str() {
                "vb_usermemid" if user_mem_id.is_none() => {
                    let negative = self.eat_operator("-");
                    let TokenKind::Number(number) = self.token().kind else {
                        return Err(self.error("VB_UserMemId requires a Long integer"));
                    };
                    user_mem_id = Some(
                        number
                            .parse::<i64>()
                            .ok()
                            .and_then(|value| {
                                i32::try_from(if negative { -value } else { value }).ok()
                            })
                            .ok_or_else(|| self.error("VB_UserMemId requires a Long integer"))?,
                    );
                }
                "vb_description" if matches!(self.token().kind, TokenKind::Text(_)) => {}
                _ => {
                    return Err(self.error(format!(
                        "Unsupported or invalid VBA member attribute {attribute}"
                    )));
                }
            }
            self.offset += 1;
            self.end_statement()?;
        }
        let default_member = user_mem_id == Some(0);
        if default_member && (private || ending == "Sub") {
            return Err(self.error("A VBA default member must be a public Function or Property"));
        }
        self.procedure_end = ending;
        self.local_constants = Some(BTreeMap::new());
        let body = self.block(&["End"])?;
        self.local_constants = None;
        validate_labels(&body, &mut Vec::new(), &mut BTreeSet::new())?;
        let mut numbered_lines = Vec::new();
        collect_numbered_lines(&body, &mut numbered_lines);
        numbered_lines.sort_unstable();
        self.word("End")?;
        self.word(ending)?;
        self.end_statement()?;
        Ok(Procedure {
            name,
            external,
            returns,
            return_range,
            private,
            default_member,
            property,
            parameters,
            param_array,
            body,
            numbered_lines,
        })
    }

    fn external_name(&mut self) -> Result<String, SourceError> {
        let TokenKind::Text(name) = &self.token().kind else {
            return Err(self.error("Expected a quoted library or entry point name"));
        };
        let name = name.clone();
        self.offset += 1;
        Ok(name)
    }

    fn event_name(&mut self) -> Result<String, SourceError> {
        let range = self.token().range;
        let (name, suffix) = self.declared_name()?;
        if name.contains('_') || suffix.is_some() {
            return Err(SourceError { range, message: "Invalid VBA event name".into() });
        }
        Ok(name)
    }

    fn event_parameters(&mut self) -> Result<Vec<Parameter>, SourceError> {
        let mut parameters: Vec<Parameter> = Vec::new();
        if !self.eat_punctuation('(') || self.eat_punctuation(')') {
            return Ok(parameters);
        }
        loop {
            let by_value = self.eat_word("ByVal");
            if !by_value {
                self.eat_word("ByRef");
            }
            if self.word_is("Optional") || self.word_is("ParamArray") {
                return Err(self.error("An Event requires positional parameters"));
            }
            let declaration = self.declaration(false, true)?;
            match &declaration.kind {
                Type::Array(_, bounds) if by_value || !bounds.is_empty() => {
                    return Err(self.error("Event array parameters must be unbounded and passed ByRef"));
                }
                Type::FixedString(_) => return Err(self.error("An Event cannot declare fixed-length string parameters")),
                _ => {}
            }
            if parameters.iter().any(|prior| prior.declaration.name == declaration.name) {
                return Err(self.error(format!("Duplicate event parameter {}", declaration.name)));
            }
            parameters.push(Parameter { declaration, by_value, default: None });
            if self.eat_punctuation(')') {
                return Ok(parameters);
            }
            self.punctuation(',')?;
        }
    }

    fn declaration(
        &mut self,
        allow_auto_new: bool,
        implicit_type: bool,
    ) -> Result<Declaration, SourceError> {
        self.declaration_with_type_source(allow_auto_new, implicit_type)
            .map(|(declaration, _)| declaration)
    }

    fn declaration_with_type_source(
        &mut self,
        allow_auto_new: bool,
        implicit_type: bool,
    ) -> Result<(Declaration, bool), SourceError> {
        let mut range = self.token().range;
        let (name, suffix_type) = self.declared_name()?;
        let bounds = if self.eat_punctuation('(') {
            let mut bounds = Vec::new();
            if !self.eat_punctuation(')') {
                for (lower, upper) in self.array_bounds()? {
                    let bound = |expr: &Expression| match self
                        .constant_value(expr, true)
                        .ok()
                        .and_then(|value| value.convert(&Type::Long).ok())
                    {
                        Some(Value::Long(index)) => Ok(index),
                        _ => Err(self.error("Array declaration requires constant Long bounds")),
                    };
                    let lower = lower
                        .as_ref()
                        .map(bound)
                        .transpose()?
                        .unwrap_or(self.array_base.unwrap_or(0));
                    let upper = bound(&upper)?;
                    if lower > upper {
                        return Err(self.error("Array upper bound precedes the lower bound"));
                    }
                    bounds.push((lower, upper));
                }
            }
            Some(bounds)
        } else {
            None
        };
        let has_as = self.eat_word("As");
        let inferred_type = implicit_type && !has_as && suffix_type.is_none();
        let (element, auto_new) = if has_as {
            if suffix_type.is_some() {
                return Err(self.error("A type-declaration character cannot accompany As"));
            }
            let auto_new = self.eat_word("New");
            let element = self.type_spec()?;
            if auto_new && (!allow_auto_new || !matches!(element, Type::Class(_))) {
                return Err(self.error("As New requires a named class variable"));
            }
            (element, auto_new)
        } else if let Some(kind) = suffix_type {
            (kind, false)
        } else if implicit_type {
            (self.default_types.for_name(&name), false)
        } else {
            (Type::Variant, false)
        };
        let inferred_type = inferred_type && element != Type::Variant;
        let kind = match bounds {
            Some(bounds) => Type::Array(Box::new(element), bounds),
            None => element,
        };
        range.end = self.tokens[self.offset - 1].range.end;
        Ok((
            Declaration {
                range,
                name,
                kind,
                public: false,
                constant: None,
                auto_new,
                with_events: false,
            },
            inferred_type,
        ))
    }

    fn enumeration(&mut self, public: bool) -> Result<(), SourceError> {
        let name = self.name()?;
        if self.enums.insert(name.clone(), BTreeMap::new()).is_some() {
            return Err(self.error(format!("Duplicate Enum {name}")));
        }
        if public {
            self.public_enums.insert(name.clone());
        }
        self.end_statement()?;
        let mut previous: Option<i32> = None;
        while !self.eat_word("End") {
            let member = self.name()?;
            let value = if self.eat_operator("=") {
                let expression = self.expression(0, 0)?;
                match self
                    .constant_value(&expression, true)
                    .map_err(|message| self.error(message))?
                    .convert(&Type::Long)
                    .map_err(|(_, message)| self.error(message))?
                {
                    Value::Long(value) => value,
                    _ => unreachable!(),
                }
            } else {
                match previous {
                    None => 0,
                    Some(value) => value
                        .checked_add(1)
                        .ok_or_else(|| self.error("Enum value overflows Long"))?,
                }
            };
            if self
                .enums
                .get_mut(&name)
                .unwrap()
                .insert(member.clone(), Value::Long(value))
                .is_some()
            {
                return Err(self.error(format!("Duplicate Enum member {member}")));
            }
            previous = Some(value);
            self.end_statement()?;
        }
        if previous.is_none() {
            return Err(self.error("An Enum must declare at least one member"));
        }
        self.word("Enum")?;
        self.end_statement()
    }

    fn constants(&mut self, public: bool) -> Result<Vec<Declaration>, SourceError> {
        let mut declarations = Vec::new();
        loop {
            let mut range = self.token().range;
            let (name, suffix_type) = self.declared_name()?;
            let declared_type = match suffix_type {
                Some(_) if self.word_is("As") => {
                    return Err(self.error("A type-declaration character cannot accompany As"));
                }
                Some(kind) => Some(kind),
                None if self.eat_word("As") => Some(self.type_spec()?),
                None => None,
            };
            if matches!(
                declared_type,
                Some(Type::Class(_) | Type::Object | Type::Record(_) | Type::FixedString(_) | Type::Array(..))
            ) {
                return Err(self.error("A VBA constant requires a scalar type"));
            }
            if !self.eat_operator("=") {
                return Err(self.error("Expected = in a VBA constant declaration"));
            }
            let expression = self.expression(0, 0)?;
            let constant = self
                .evaluate_constant(&expression, false)
                .map_err(|message| self.error(message))?;
            let kind = declared_type.unwrap_or(constant.kind);
            let value = constant
                .value
                .convert(&kind)
                .map_err(|(_, message)| self.error(message))?;
            let constants = self
                .local_constants
                .as_mut()
                .unwrap_or(&mut self.module_constants);
            if constants
                .insert(
                    name.clone(),
                    ConstantValue {
                        kind: kind.clone(),
                        value: value.clone(),
                    },
                )
                .is_some()
            {
                return Err(self.error(format!("Duplicate constant {name}")));
            }
            range.end = self.tokens[self.offset - 1].range.end;
            declarations.push(Declaration {
                range,
                name,
                kind,
                public,
                constant: Some(value),
                auto_new: false,
                with_events: false,
            });
            if !self.eat_punctuation(',') {
                return Ok(declarations);
            }
        }
    }

    fn constant_value(
        &self,
        expression: &Expression,
        allow_intrinsics: bool,
    ) -> Result<Value, &'static str> {
        self.evaluate_constant(expression, allow_intrinsics)
            .map(|constant| constant.value)
    }

    fn evaluate_constant(
        &self,
        expression: &Expression,
        allow_intrinsics: bool,
    ) -> Result<ConstantValue, &'static str> {
        let (regional, collator) = self.constant_locale.get_or_init(|| {
            let locale = crate::collation::system_locale(None);
            let regional = crate::regional::Regional::from_system_locale(locale.as_ref());
            (regional, crate::collation::system_collator(locale))
        });
        let environment = ConstantEnvironment {
            regional,
            text: self.compare_text.then_some(collator),
            allow_intrinsics,
            project_enum_types: &self.enum_types,
        };
        constant_value(expression, &environment, &|name| {
            let (name, kind) = Type::identifier_suffix(name);
            let local = self
                .local_constants
                .as_ref()
                .and_then(|locals| locals.get(name))
                .or_else(|| self.module_constants.get(name))
                .cloned()
                .or_else(|| {
                    enum_member(&self.enums, name)
                        .cloned()
                        .map(ConstantValue::from_value)
                });
            let value = match local {
                Some(constant) => Some(constant),
                None => self.project_constants.lookup(name)?,
            };
            Ok(value.filter(|constant| kind.as_ref().is_none_or(|kind| *kind == constant.kind)))
        })
    }

    fn array_bounds(&mut self) -> Result<Vec<(Option<Expression>, Expression)>, SourceError> {
        let mut bounds = Vec::new();
        loop {
            if bounds.len() == 60 {
                return Err(self.error("VBA arrays support up to 60 dimensions"));
            }
            let first = self.expression(0, 0)?;
            bounds.push(if self.eat_word("To") {
                (Some(first), self.expression(0, 0)?)
            } else {
                (None, first)
            });
            if !self.eat_punctuation(',') {
                self.punctuation(')')?;
                return Ok(bounds);
            }
        }
    }

    fn array_target(&mut self) -> Result<Expression, SourceError> {
        let mut target = if self.token().kind == TokenKind::Punctuation('.') {
            if self.with_paths.is_empty() {
                return Err(self.error("Unqualified member outside With block"));
            }
            Expression::WithObject
        } else {
            Expression::Name(self.name_with_type_character()?)
        };
        for _ in 0..64 {
            if !self.eat_punctuation('.') {
                return Ok(target);
            }
            target = Expression::Member {
                object: Box::new(target),
                name: self.name()?,
                arguments: Vec::new(),
            };
        }
        if self.token().kind == TokenKind::Punctuation('.') {
            return Err(self.error("Too many VBA member accesses"));
        }
        Ok(target)
    }

    fn resize_arrays(&mut self) -> Result<Instruction, SourceError> {
        let preserve = self.eat_word("Preserve");
        let mut arrays = Vec::new();
        loop {
            let target = self.array_target()?;
            self.punctuation('(')?;
            let bounds = self.array_bounds()?;
            let suffix = match &target {
                Expression::Name(name) => Type::identifier_suffix(name).1,
                _ => None,
            };
            let element = match suffix {
                Some(_) if self.word_is("As") => {
                    return Err(self.error("A type-declaration character cannot accompany As"));
                }
                Some(kind) => Some(kind),
                None if self.word_is("As") => Some(self.optional_type()?),
                None => None,
            };
            arrays.push(ResizeArray {
                target,
                bounds,
                element,
            });
            if !self.eat_punctuation(',') {
                return Ok(Instruction::ReDim { preserve, arrays });
            }
        }
    }

    fn optional_type(&mut self) -> Result<Type, SourceError> {
        if !self.eat_word("As") {
            return Ok(Type::Variant);
        }
        self.type_spec()
    }

    fn record_declaration(&mut self, public: bool) -> Result<(), SourceError> {
        let TokenKind::Word(display_name) = self.token().kind else {
            return Err(self.error("Expected the name of a user-defined type"));
        };
        let name = self.name()?;
        if self.record_types.contains_key(&name) || self.enum_types.contains(&name) {
            return Err(self.error(format!("Duplicate VBA type {name}")));
        }
        self.end_statement()?;
        let mut fields = Vec::new();
        let mut names = BTreeSet::new();
        let mut depth = 1;
        loop {
            self.skip_separators();
            if self.eat_word("End") {
                self.word("Type")?;
                self.end_statement()?;
                break;
            }
            if fields.len() == 1024 {
                return Err(self.error("VBA user-defined type field limit exceeded"));
            }
            let field = self.name()?;
            let bounds = if self.eat_punctuation('(') {
                Some(if self.eat_punctuation(')') { Vec::new() } else {
                    let bounds = self.array_bounds()?;
                    let base = self.array_base.unwrap_or(0);
                    bounds.into_iter().map(|(first, last)| {
                        let first = first.as_ref().map(|expression| self.record_array_bound(expression)).transpose()?.unwrap_or(base);
                        let last = self.record_array_bound(&last)?;
                        if first > last { return Err(self.error("Reversed user-defined type array bounds")); }
                        Ok((first, last))
                    }).collect::<Result<Vec<_>, SourceError>>()?
                })
            } else { None };
            self.word("As")?;
            let kind = self.type_spec()?;
            if matches!(&kind, Type::Class(class) if host_type(class).is_none()) {
                return Err(self.error("This record field type must be declared before use"));
            }
            if let Type::Record(record) = &kind {
                depth = depth.max(record.depth + 1);
                if depth > 32 {
                    return Err(self.error("VBA user-defined type nesting limit exceeded"));
                }
            }
            let kind = if let Some(bounds) = bounds { Type::Array(Box::new(kind), bounds) } else { kind };
            if !names.insert(field.clone()) {
                return Err(self.error(format!("Duplicate user-defined type field {field}")));
            }
            fields.push((field, kind));
            self.end_statement()?;
        }
        if fields.is_empty() { return Err(self.error("A VBA user-defined type must have at least one field")); }
        let record = self.project_constants.own_record(&name).filter(|record| record.fields == fields)
            .unwrap_or_else(|| Arc::new(RecordType { name: display_name.to_owned(), fields, depth }));
        if public { self.public_records.insert(name.clone()); }
        self.record_types.insert(name, record);
        Ok(())
    }

    fn record_array_bound(&self, expression: &Expression) -> Result<i32, SourceError> {
        self.constant_value(expression, true).and_then(|value| value.into_long().map_err(|(_, message)| message))
            .map_err(|message| self.error(message))
    }

    fn type_spec(&mut self) -> Result<Type, SourceError> {
        if self.any_parameter_type && self.eat_word("Any") {
            return Ok(Type::Variant);
        }
        let mut name = self.name()?;
        if self.eat_punctuation('.') {
            name.push('.');
            name.push_str(&self.name()?);
            if let Some(record) = self.project_constants.lookup_record(&name).map_err(|message| self.error(message))? {
                return Ok(Type::Record(record));
            }
            let host_type = host_type(&name);
            if library_enum(&name)
                || host_type.is_none() && self.project_constants.is_library_enum(&name)
            {
                return Ok(Type::Long);
            }
            return Ok(Type::Class(host_type.unwrap_or(&name).to_owned()));
        }
        match name.as_str() {
            "variant" => Ok(Type::Variant),
            "byte" => Ok(Type::Byte),
            "integer" => Ok(Type::Integer),
            "long" => Ok(Type::Long),
            "longptr" => Ok(Type::LONG_PTR),
            "longlong" if cfg!(target_pointer_width = "64") => Ok(Type::LongLong),
            "longlong" => Err(self.error("LongLong requires a 64-bit VBA host")),
            "single" => Ok(Type::Single),
            "double" => Ok(Type::Double),
            "currency" => Ok(Type::Currency),
            "date" => Ok(Type::Date),
            "decimal" => Err(self.error("Decimal is only available as a Variant subtype")),
            "boolean" => Ok(Type::Boolean),
            "string" if self.eat_operator("*") => {
                let length = self.expression(100, 0)?;
                match self.constant_value(&length, true) {
                    Ok(Value::Integer(length)) if length > 0 => {
                        Ok(Type::FixedString(length as usize))
                    }
                    Ok(Value::Long(length)) if (1..=65_526).contains(&length) => {
                        Ok(Type::FixedString(length as usize))
                    }
                    _ => Err(self.error(
                        "A fixed-length VBA string requires an integer length from 1 to 65526",
                    )),
                }
            }
            "string" => Ok(Type::String),
            "object" => Ok(Type::Object),
            name if let Some(record) = self.record_types.get(name) => Ok(Type::Record(Arc::clone(record))),
            name if self.enum_types.contains(name) || self.enums.contains_key(name) => {
                Ok(Type::Long)
            }
            name if library_enum(name)
                || host_type(name).is_none() && self.project_constants.is_library_enum(name) =>
            {
                Ok(Type::Long)
            }
            name => Ok(self.project_constants.lookup_record(name).map_err(|message| self.error(message))?
                .map_or_else(|| Type::Class(name.to_string()), Type::Record)),
        }
    }

    fn declarations(&mut self) -> Result<Vec<Declaration>, SourceError> {
        let mut declared = vec![self.declaration(true, true)?];
        while self.eat_punctuation(',') {
            declared.push(self.declaration(true, true)?);
        }
        Ok(declared)
    }

    fn block(&mut self, terminators: &[&str]) -> Result<Vec<Statement>, SourceError> {
        if self.block_depth >= 64 {
            return Err(self.error("Too many nested VBA blocks"));
        }
        self.block_depth += 1;
        let mut body = Vec::new();
        while !terminators.iter().any(|name| {
            self.word_is(name) && (*name != "End" || self.tokens.get(self.offset + 1).is_some_and(|token| {
                matches!(token.kind, TokenKind::Word(word) if ["Sub", "Function", "Property", "If", "Select", "With"]
                    .iter().any(|ending| word.eq_ignore_ascii_case(ending)))
            }))
        }) {
            if self.token().kind == TokenKind::EndFile {
                return Err(self.error("Unclosed VBA block"));
            }
            if let Some(label) = self.line_label()? {
                body.push(label);
                self.skip_separators();
            } else {
                let statement = self.statement()?;
                let next_outer_counter = matches!(
                    statement.kind,
                    Instruction::For { .. } | Instruction::ForEach { .. }
                ) && self.token().kind == TokenKind::Punctuation(',')
                    && terminators.contains(&"Next");
                body.push(statement);
                if next_outer_counter {
                    // An explicit Next can end directly nested For blocks in order.
                    break;
                }
                self.end_statement()?;
            }
        }
        self.block_depth -= 1;
        Ok(body)
    }

    fn line_label(&mut self) -> Result<Option<Statement>, SourceError> {
        let range = self.token().range;
        if self.word_is("Randomize")
            || self.word_is("End")
            || self.word_is("Stop")
            || self.offset > 0 && self.tokens[self.offset - 1].range.line == range.line
        {
            return Ok(None);
        }
        let colon = self
            .tokens
            .get(self.offset + 1)
            .is_some_and(|next| next.kind == TokenKind::Punctuation(':'));
        if !(matches!(self.token().kind, TokenKind::Number(_))
            || self.bare_octal_digits().is_some()
            || colon && matches!(self.token().kind, TokenKind::Word(_)))
        {
            return Ok(None);
        }
        let label = self.label_name()?;
        self.eat_punctuation(':');
        Ok(Some(Statement {
            range,
            selection_end: range.end,
            kind: Instruction::Label(label),
        }))
    }

    fn label_name(&mut self) -> Result<String, SourceError> {
        let (text, consumed) = if let TokenKind::Number(text) = self.token().kind {
            (Cow::Borrowed(text), 1)
        } else if let Some(digits) = self.bare_octal_digits() {
            (Cow::Owned(format!("&O{digits}")), 2)
        } else {
            return self.name();
        };
        let digits = text.strip_suffix(['%', '&', '^']).unwrap_or(&text);
        let numeric_label = matches!(digits.as_bytes(), [b'&', b'H' | b'h' | b'O' | b'o', ..])
            || digits.bytes().all(|byte| byte.is_ascii_digit());
        let number = match numeric_label.then(|| literal(&text).ok()).flatten() {
            Some(Value::Integer(number)) => Some(i32::from(number)),
            Some(Value::Long(number)) => Some(number),
            Some(Value::LongLong(number)) => i32::try_from(number).ok(),
            _ => None,
        }
        .filter(|number| *number >= 0)
        .ok_or_else(|| self.error("Invalid VBA line number"))?;
        self.offset += consumed;
        Ok(number.to_string())
    }

    fn bare_octal_digits(&self) -> Option<&'a str> {
        let ampersand = self.token();
        let next = self.tokens.get(self.offset + 1)?;
        if ampersand.kind != TokenKind::Operator("&") || ampersand.range.end != next.range.start {
            return None;
        }
        let TokenKind::Number(text) = next.kind else {
            return None;
        };
        let digits = text.strip_suffix(['%', '&', '^']).unwrap_or(text);
        digits
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'7'))
            .then_some(text)
    }

    fn eat_jump(&mut self, joined: &str, suffix: &str) -> bool {
        if self.eat_word(joined) {
            return true;
        }
        if self.word_is("Go")
            && matches!(self.tokens.get(self.offset + 1).map(|token| &token.kind),
                Some(TokenKind::Word(word)) if word.eq_ignore_ascii_case(suffix))
        {
            self.offset += 2;
            return true;
        }
        false
    }

    fn on_statement(&mut self) -> Result<Instruction, SourceError> {
        if self.eat_word("Error") {
            if self.eat_word("Resume") {
                self.word("Next")?;
                return Ok(Instruction::OnErrorResumeNext(true));
            }
            self.word("GoTo")?;
            let label = self.label_name()?;
            return Ok(if label == "0" {
                Instruction::OnErrorResumeNext(false)
            } else {
                Instruction::OnErrorGoTo(label)
            });
        }
        let selector = self.expression(0, 0)?;
        let subroutine = self.eat_word("GoSub");
        if !subroutine {
            self.word("GoTo")?;
        }
        let mut destinations = vec![self.label_name()?];
        while self.eat_punctuation(',') {
            destinations.push(self.label_name()?);
        }
        Ok(Instruction::ComputedBranch {
            selector,
            destinations,
            subroutine,
        })
    }

    fn statement(&mut self) -> Result<Statement, SourceError> {
        let first = self.offset;
        let range = self.token().range;
        let kind = if self.word_is("Dim") || self.word_is("Static") {
            let persistent = self.eat_word("Static");
            if !persistent {
                self.word("Dim")?;
                if self.word_is("Shared")
                    && self.tokens.get(self.offset + 1).is_some_and(|token| {
                        matches!(token.kind, TokenKind::Word(word) if !word.eq_ignore_ascii_case("As"))
                    })
                {
                    self.offset += 1;
                }
            }
            Instruction::Declare {
                variables: self.declarations()?,
                persistent: persistent || self.static_procedure,
            }
        } else if self.eat_word("Const") {
            Instruction::Declare {
                variables: self.constants(false)?,
                persistent: false,
            }
        } else if self.eat_word("ReDim") {
            self.resize_arrays()?
        } else if self.eat_word("Erase") {
            let mut targets = vec![self.array_target()?];
            while self.eat_punctuation(',') {
                targets.push(self.array_target()?);
            }
            Instruction::Erase(targets)
        } else if self.eat_word("RaiseEvent") {
            let name = self.event_name()?;
            let arguments = if self.eat_punctuation('(') {
                self.arguments(')', 0, false)?
            } else {
                Vec::new()
            };
            Instruction::RaiseEvent(name, arguments)
        } else if self.eat_word("Randomize") {
            let seed = if self.separator() || self.word_is("Else") {
                None
            } else {
                Some(self.expression(0, 0)?)
            };
            Instruction::Randomize(seed)
        } else if self.eat_word("Stop") {
            Instruction::Stop
        } else if self.eat_word("End") {
            Instruction::EndProject
        } else if self.eat_word("Debug") {
            self.punctuation('.')?;
            if self.eat_word("Assert") {
                Instruction::Assert(self.expression(0, 0)?)
            } else {
                self.word("Print")?;
                Instruction::Print(self.output_arguments()?)
            }
        } else if self.eat_word("Open") {
            let path = self.expression(0, 0)?;
            let specified = self.eat_word("For");
            let mut mode = if !specified {
                InputMode::Random
            } else if self.eat_word("Input") {
                InputMode::Sequential
            } else if self.eat_word("Output") {
                InputMode::Output
            } else if self.eat_word("Append") {
                InputMode::Append
            } else if self.eat_word("Binary") {
                InputMode::Binary
            } else {
                self.word("Random")?;
                InputMode::Random
            };
            if self.eat_word("Access") {
                let read = self.eat_word("Read");
                let write = self.eat_word("Write");
                mode = match (mode, read, write) {
                    (InputMode::Output | InputMode::Append, false, true) => mode,
                    (InputMode::Append, true, true) => mode,
                    (InputMode::Binary, false, true) => InputMode::BinaryOutput,
                    (InputMode::Random, false, true) => InputMode::RandomOutput,
                    (InputMode::Binary, true, true) => InputMode::BinaryReadWrite,
                    (InputMode::Random, true, true) => InputMode::RandomReadWrite,
                    (InputMode::Binary | InputMode::Random | InputMode::Sequential, true, false) => mode,
                    (InputMode::Sequential, _, _) => {
                        return Err(self.error("Open For Input only supports Access Read"));
                    }
                    _ => return Err(self.error("Unsupported access for this file mode")),
                };
            }
            self.eat_word("Shared");
            if self.word_is("Lock") {
                return Err(self.error(if matches!(mode, InputMode::Sequential) {
                    "Open For Input lock modes are not supported"
                } else {
                    "VBA file lock modes are not supported"
                }));
            }
            self.word("As")?;
            self.eat_punctuation('#');
            let number = self.expression(0, 0)?;
            let record_length = if self.eat_word("Len") {
                if !self.eat_operator("=") {
                    return Err(self.error("Expected = after the record length keyword"));
                }
                Some(self.expression(0, 0)?)
            } else {
                None
            };
            Instruction::OpenInput { path, number, mode, record_length }
        } else if self.word_is("Print") && self.tokens.get(self.offset + 1).is_some_and(|token| matches!(token.kind, TokenKind::Punctuation('#'))) {
            self.offset += 2;
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            Instruction::PrintOutput { number, items: self.output_arguments()? }
        } else if self.word_is("Width") && self.tokens.get(self.offset + 1).is_some_and(|token| matches!(token.kind, TokenKind::Punctuation('#'))) {
            self.offset += 2;
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            Instruction::OutputWidth { number, width: self.expression(0, 0)? }
        } else if self.word_is("Write") && self.tokens.get(self.offset + 1).is_some_and(|token| matches!(token.kind, TokenKind::Punctuation('#'))) {
            self.offset += 2;
            let number = self.expression(0, 0)?;
            let mut values = Vec::new();
            if self.eat_punctuation(',') && !self.separator() && !self.word_is("Else") {
                loop {
                    values.push(self.expression(0, 0)?);
                    if !self.eat_punctuation(',') {
                        break;
                    }
                }
            }
            Instruction::WriteOutput { number, values }
        } else if self.word_is("Get") || self.word_is("Put") {
            let put = self.eat_word("Put");
            if !put {
                self.word("Get")?;
            }
            self.eat_punctuation('#');
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            let position = if self.eat_punctuation(',') {
                None
            } else {
                let position = self.expression(0, 0)?;
                self.punctuation(',')?;
                Some(position)
            };
            if put {
                Instruction::PutOutput { number, position, source: self.expression(0, 0)? }
            } else {
                let target = self.input_variable()?;
                Instruction::GetInput { number, position, target }
            }
        } else if self.word_is("Reset")
            && self.tokens.get(self.offset + 1).is_some_and(|token| {
                matches!(
                    token.kind,
                    TokenKind::EndLine | TokenKind::EndFile | TokenKind::Punctuation(':')
                ) || matches!(token.kind, TokenKind::Word(word) if word.eq_ignore_ascii_case("Else"))
            })
        {
            self.offset += 1;
            Instruction::CloseFiles(Vec::new())
        } else if self.eat_word("Close") {
            let mut numbers = Vec::new();
            if !self.separator() && !self.word_is("Else") {
                loop {
                    self.eat_punctuation('#');
                    numbers.push(self.expression(0, 0)?);
                    if !self.eat_punctuation(',') {
                        break;
                    }
                }
            }
            Instruction::CloseFiles(numbers)
        } else if self.eat_word("Seek") {
            self.eat_punctuation('#');
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            let position = self.expression(0, 0)?;
            Instruction::SeekFile { number, position }
        } else if self.word_is("Line")
            && self.tokens.get(self.offset + 1).is_some_and(
                |token| matches!(token.kind, TokenKind::Word(word) if word.eq_ignore_ascii_case("Input")),
            )
        {
            self.offset += 2;
            self.punctuation('#')?;
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            let target = self.expression(0, 0)?;
            Instruction::LineInput { number, target }
        } else if self.word_is("Input")
            && self.tokens.get(self.offset + 1).is_some_and(|token| {
                token.kind == TokenKind::Punctuation('#')
            })
        {
            self.offset += 2;
            let number = self.expression(0, 0)?;
            self.punctuation(',')?;
            let mut targets = vec![self.input_variable()?];
            while self.eat_punctuation(',') {
                targets.push(self.input_variable()?);
            }
            Instruction::InputFields { number, targets }
        } else if self.eat_word("On") {
            self.on_statement()?
        } else if self.eat_word("Error") {
            Instruction::Error(self.expression(0, 0)?)
        } else if self.eat_word("Resume") {
            if self.eat_word("Next") {
                Instruction::ResumeNext
            } else if self.separator() || self.word_is("Else") {
                Instruction::ResumeCurrent
            } else {
                let label = self.label_name()?;
                if label == "0" {
                    Instruction::ResumeCurrent
                } else {
                    Instruction::ResumeAt(label)
                }
            }
        } else if self.eat_jump("GoTo", "To") {
            Instruction::GoTo(self.label_name()?)
        } else if self.eat_jump("GoSub", "Sub") {
            Instruction::GoSub(self.label_name()?)
        } else if self.eat_word("Return") {
            Instruction::Return
        } else if self.eat_word("Exit") {
            let loop_kind = if self.eat_word("Do") {
                Some(LoopKind::Do)
            } else if self.eat_word("For") {
                Some(LoopKind::For)
            } else {
                None
            };
            if let Some(kind) = loop_kind {
                if !self.loops.iter().any(|active| active.kind() == kind) {
                    return Err(SourceError {
                        range,
                        message: format!("Exit {kind:?} requires a corresponding loop"),
                    });
                }
                Instruction::ExitLoop(kind)
            } else {
                self.word(self.procedure_end)?;
                Instruction::ExitProcedure
            }
        } else if self.eat_word("If") {
            self.if_statement(range)?
        } else if self.eat_word("Select") {
            self.select_statement()?
        } else if self.eat_word("With") {
            let object = self.expression(0, 0)?;
            self.end_statement()?;
            self.with_paths.push(self.type_of_path(&object));
            let body = self.block(&["End"])?;
            self.with_paths.pop();
            self.word("End")?;
            self.word("With")?;
            Instruction::With { object, body }
        } else if self.eat_word("While") {
            let expression = self.expression(0, 0)?;
            self.end_statement()?;
            let body = self.block(&["Wend"])?;
            self.word("Wend")?;
            Instruction::Loop {
                condition: Some(LoopCondition {
                    range,
                    expression,
                    until: false,
                    after_body: false,
                }),
                body,
                exit_do: false,
            }
        } else if self.eat_word("Do") {
            let before = self.loop_condition(range, false)?;
            self.end_statement()?;
            self.loops.push(ParserLoop::Do);
            let body = self.block(&["Loop"])?;
            self.loops.pop();
            let end_range = self.token().range;
            self.word("Loop")?;
            let after = self.loop_condition(end_range, true)?;
            if before.is_some() && after.is_some() {
                return Err(SourceError {
                    range: end_range,
                    message: "A Do loop can only have one condition".into(),
                });
            }
            Instruction::Loop {
                condition: before.or(after),
                body,
                exit_do: true,
            }
        } else if self.eat_word("For") {
            if self.eat_word("Each") {
                let counter_range = self.token().range;
                let name = self.name()?;
                self.word("In")?;
                let collection = self.expression(0, 0)?;
                let selection_end = self.tokens[self.offset - 1].range.end;
                let (body, _) = self.for_body(&name, counter_range)?;
                return Ok(Statement {
                    range,
                    selection_end,
                    kind: Instruction::ForEach {
                        name,
                        collection,
                        body,
                    },
                });
            }
            let counter_range = self.token().range;
            let name = self.name()?;
            if !self.eat_operator("=") {
                return Err(self.error("Expected = in For statement"));
            }
            let start = self.expression(0, 0)?;
            self.word("To")?;
            let end = self.expression(0, 0)?;
            let step = self
                .eat_word("Step")
                .then(|| self.expression(0, 0))
                .transpose()?;
            let (body, next_range) = self.for_body(&name, counter_range)?;
            Instruction::For {
                name,
                start,
                end,
                step,
                body,
                next_range,
            }
        } else {
            let call = self.eat_word("Call");
            let set = !call && self.eat_word("Set");
            let let_assignment = !call && !set && self.eat_word("Let");
            let alignment = if !call && !set && !let_assignment {
                if self.eat_word("LSet") {
                    Some(false)
                } else {
                    self.eat_word("RSet").then_some(true)
                }
            } else {
                None
            };
            let head = if matches!(self.token().kind, TokenKind::Punctuation('.' | '!')) {
                self.with_object()?
            } else if let TokenKind::Foreign(text) = self.token().kind {
                self.offset += 1;
                Expression::Call("evaluate".into(), vec![Expression::Text(text.into())])
            } else {
                let name = self.referenced_name()?;
                if self.eat_punctuation('(') {
                    let arguments = self.arguments(')', 0, input_function_name(&name))?;
                    Expression::Call(name, arguments)
                } else {
                    Expression::Name(name)
                }
            };
            let bare_call = !call && !set && !let_assignment && alignment.is_none();
            let mut target = self.member_tail(head, 0, bare_call)?;
            let foreign_member = matches!(self.tokens[self.offset - 1].kind, TokenKind::Foreign(_))
                && matches!(target, Expression::Member { .. });
            if !call && self.eat_operator("=") {
                if foreign_member {
                    target = Expression::Member {
                        object: Box::new(target),
                        name: "value".into(),
                        arguments: Vec::new(),
                    };
                }
                let value = self.expression(0, 0)?;
                if set {
                    Instruction::Set(target, value)
                } else if let Some(right) = alignment {
                    Instruction::AlignString {
                        target,
                        value,
                        right,
                    }
                } else {
                    Instruction::Assign(target, value)
                }
            } else if set || let_assignment || alignment.is_some() {
                return Err(self.error("Expected = in assignment"));
            } else if let Expression::Name(name) = target {
                let arguments = if call {
                    Vec::new()
                } else {
                    self.statement_arguments()?
                };
                Instruction::Invoke(name, arguments)
            } else {
                let mut target = target;
                if !call
                    && let Expression::Member { arguments, .. } = &mut target
                    && arguments.is_empty()
                {
                    *arguments = self.statement_arguments()?;
                }
                Instruction::Evaluate(target)
            }
        };
        let consumed = &self.tokens[first..self.offset];
        let selection_end = if branch_bodies(&kind).next().is_some() {
            let mut end = range.end;
            for token in consumed {
                if matches!(token.kind, TokenKind::EndLine | TokenKind::Punctuation(':')) {
                    break;
                }
                end = token.range.end;
                if matches!(kind, Instruction::Branch { .. })
                    && matches!(token.kind, TokenKind::Word(word) if word.eq_ignore_ascii_case("Then"))
                {
                    break;
                }
            }
            end
        } else {
            consumed.last().map_or(range.end, |token| token.range.end)
        };
        Ok(Statement { range, selection_end, kind })
    }

    fn statement_arguments(&mut self) -> Result<Vec<Expression>, SourceError> {
        let end = |parser: &Self| {
            parser.separator()
                || parser.word_is("Else")
                || parser.token().kind == TokenKind::EndFile
        };
        let mut arguments = Vec::new();
        if end(self) {
            return Ok(arguments);
        }
        loop {
            let omitted = end(self) || self.token().kind == TokenKind::Punctuation(',');
            self.push_argument(&mut arguments, 0, omitted)?;
            if !self.eat_punctuation(',') {
                return Ok(arguments);
            }
        }
    }

    fn input_variable(&mut self) -> Result<Expression, SourceError> {
        let range = self.token().range;
        let expression = self.expression(0, 0)?;
        match expression {
            Expression::Name(_)
            | Expression::Call(..)
            | Expression::Member { .. }
            | Expression::Index(..) => Ok(expression),
            _ => Err(SourceError {
                range,
                message: "Input # requires a variable target".into(),
            }),
        }
    }

    fn for_body(
        &mut self,
        name: &str,
        counter_range: SourceRange,
    ) -> Result<(Vec<Statement>, SourceRange), SourceError> {
        let (counter, _) = Type::identifier_suffix(name);
        if self.loops.iter().any(
            |active| matches!(active, ParserLoop::For(active_counter) if active_counter == counter),
        ) {
            return Err(SourceError {
                range: counter_range,
                message: "For control variable already in use".into(),
            });
        }
        self.end_statement()?;
        self.loops.push(ParserLoop::For(counter.into()));
        let body = self.block(&["Next"])?;
        self.loops.pop();
        let next_range = self.token().range;
        let continued = self.eat_punctuation(',');
        if !continued {
            self.word("Next")?;
            if self.separator() || self.token().kind == TokenKind::EndFile {
                return Ok((body, next_range));
            }
        }
        let range = self.token().range;
        if self.name()? != name {
            return Err(SourceError {
                range,
                message: "Next must name the matching For counter".into(),
            });
        }
        Ok((body, next_range))
    }

    fn if_statement(&mut self, range: SourceRange) -> Result<Instruction, SourceError> {
        let test = self.expression(0, 0)?;
        self.word("Then")?;
        let mut arms = Vec::new();
        let otherwise;
        if self.token().kind == TokenKind::EndLine {
            self.end_statement()?;
            let body = self.block(&["ElseIf", "Else", "End"])?;
            arms.push(BranchArm { range, test, body });
            while self.word_is("ElseIf") {
                let range = self.token().range;
                self.word("ElseIf")?;
                let test = self.expression(0, 0)?;
                self.word("Then")?;
                self.end_statement()?;
                let body = self.block(&["ElseIf", "Else", "End"])?;
                arms.push(BranchArm { range, test, body });
            }
            otherwise = if self.eat_word("Else") {
                self.end_statement()?;
                self.block(&["End"])?
            } else {
                Vec::new()
            };
            self.word("End")?;
            self.word("If")?;
        } else {
            let body = self.inline_statements()?;
            arms.push(BranchArm { range, test, body });
            otherwise = if self.eat_word("Else") {
                self.inline_statements()?
            } else {
                Vec::new()
            };
        }
        Ok(Instruction::Branch { arms, otherwise })
    }

    fn select_statement(&mut self) -> Result<Instruction, SourceError> {
        self.word("Case")?;
        let value = self.expression(0, 0)?;
        self.end_statement()?;
        let mut cases = Vec::new();
        let mut otherwise = Vec::new();
        while self.word_is("Case") {
            let range = self.token().range;
            self.word("Case")?;
            if self.eat_word("Else") {
                self.end_statement()?;
                otherwise = self.block(&["End", "Case"])?;
                break;
            }
            let mut clauses = vec![self.case_clause()?];
            while self.eat_punctuation(',') {
                clauses.push(self.case_clause()?);
            }
            self.end_statement()?;
            let body = self.block(&["Case", "End"])?;
            cases.push(CaseArm {
                range,
                clauses,
                body,
            });
        }
        self.word("End")?;
        self.word("Select")?;
        Ok(Instruction::Select {
            value,
            cases,
            otherwise,
        })
    }

    fn split_comparison(&self) -> Option<Binary> {
        let next = self.tokens.get(self.offset + 1).map(|token| &token.kind);
        match (&self.token().kind, next) {
            (TokenKind::Operator("="), Some(TokenKind::Operator(">")))
            | (TokenKind::Operator(">"), Some(TokenKind::Operator("="))) => {
                Some(Binary::GreaterEqual)
            }
            (TokenKind::Operator("="), Some(TokenKind::Operator("<")))
            | (TokenKind::Operator("<"), Some(TokenKind::Operator("="))) => Some(Binary::LessEqual),
            (TokenKind::Operator(">"), Some(TokenKind::Operator("<")))
            | (TokenKind::Operator("<"), Some(TokenKind::Operator(">"))) => Some(Binary::NotEqual),
            _ => None,
        }
    }

    fn case_clause(&mut self) -> Result<CaseClause, SourceError> {
        let explicit_comparison = self.eat_word("Is");
        if let Some(operator) = self.split_comparison() {
            self.offset += 2;
            return Ok(CaseClause::Comparison(operator, self.expression(0, 0)?));
        }
        if let Some((
            comparison @ (Binary::Equal
            | Binary::NotEqual
            | Binary::Less
            | Binary::LessEqual
            | Binary::Greater
            | Binary::GreaterEqual),
            _,
        )) = precedence(&self.token().kind)
        {
            self.offset += 1;
            return Ok(CaseClause::Comparison(comparison, self.expression(0, 0)?));
        }
        if explicit_comparison {
            return Err(self.error("Expected a comparison operator after Case Is"));
        }
        let start = self.expression(0, 0)?;
        if self.eat_word("To") {
            Ok(CaseClause::Between(start, self.expression(0, 0)?))
        } else {
            Ok(CaseClause::Comparison(Binary::Equal, start))
        }
    }

    fn inline_statements(&mut self) -> Result<Vec<Statement>, SourceError> {
        let mut statements = vec![self.inline_statement()?];
        while self.eat_punctuation(':') {
            if self.separator() || self.word_is("Else") || self.token().kind == TokenKind::EndFile {
                break;
            }
            statements.push(self.inline_statement()?);
        }
        Ok(statements)
    }

    fn loop_condition(
        &mut self,
        range: SourceRange,
        after_body: bool,
    ) -> Result<Option<LoopCondition>, SourceError> {
        let until = self.eat_word("Until");
        if !until && !self.eat_word("While") {
            return Ok(None);
        }
        Ok(Some(LoopCondition {
            range,
            expression: self.expression(0, 0)?,
            until,
            after_body,
        }))
    }

    fn inline_statement(&mut self) -> Result<Statement, SourceError> {
        if self.block_depth >= 64 {
            return Err(self.error("Too many nested VBA statements"));
        }
        self.block_depth += 1;
        let result = self.statement();
        self.block_depth -= 1;
        result
    }

    fn output_arguments(&mut self) -> Result<Vec<PrintItem>, SourceError> {
        let mut items = Vec::new();
        while !self.separator() && !self.word_is("Else") && self.token().kind != TokenKind::EndFile
        {
            // A qualifying suffix makes Tab or Spc an expression receiver.
            let member = self.tokens.get(self.offset + 1).is_some_and(|token| {
                matches!(token.kind, TokenKind::Punctuation('.' | '!'))
            });
            let item = if self.eat_punctuation(',') {
                PrintItem::Comma
            } else if self.eat_punctuation(';') {
                PrintItem::Semicolon
            } else if !member && self.eat_word("Spc") {
                self.punctuation('(')?;
                let expression = self.expression(0, 0)?;
                self.punctuation(')')?;
                PrintItem::Spaces(expression)
            } else if !member && self.eat_word("Tab") {
                let column = if self.eat_punctuation('(') {
                    let expression = self.expression(0, 0)?;
                    self.punctuation(')')?;
                    Some(expression)
                } else {
                    None
                };
                PrintItem::Tab(column)
            } else {
                PrintItem::Expression(self.expression(0, 0)?)
            };
            items.push(item);
        }
        Ok(items)
    }

    fn arguments(
        &mut self,
        close: char,
        depth: u8,
        marked_file_number: bool,
    ) -> Result<Vec<Expression>, SourceError> {
        let mut arguments = Vec::new();
        if !self.eat_punctuation(close) {
            loop {
                if marked_file_number && arguments.len() == 1 {
                    self.eat_punctuation('#');
                }
                let omitted = self.token().kind == TokenKind::Punctuation(',')
                    || self.token().kind == TokenKind::Punctuation(close);
                self.push_argument(&mut arguments, depth + 1, omitted)?;
                if self.eat_punctuation(close) {
                    break;
                }
                self.punctuation(',')?;
            }
        }
        Ok(arguments)
    }

    fn push_argument(
        &mut self,
        arguments: &mut Vec<Expression>,
        depth: u8,
        omitted: bool,
    ) -> Result<(), SourceError> {
        let range = self.token().range;
        let argument = if omitted {
            Expression::Omitted
        } else {
            self.argument(depth)?
        };
        if matches!(arguments.last(), Some(Expression::NamedArgument(..)))
            && !matches!(argument, Expression::NamedArgument(..))
        {
            return Err(SourceError {
                range,
                message: "Positional argument after named argument".into(),
            });
        }
        arguments.push(argument);
        Ok(())
    }

    fn argument(&mut self, depth: u8) -> Result<Expression, SourceError> {
        if matches!(self.token().kind, TokenKind::Word(_))
            && self
                .tokens
                .get(self.offset + 1)
                .is_some_and(|token| token.kind == TokenKind::Operator(":="))
        {
            let name = self.name()?;
            self.offset += 1;
            return Ok(Expression::NamedArgument(
                name,
                Box::new(self.expression(0, depth)?),
            ));
        }
        self.expression(0, depth)
    }

    fn member_tail(
        &mut self,
        mut root: Expression,
        depth: u8,
        bare_call: bool,
    ) -> Result<Expression, SourceError> {
        let mut members = 0;
        loop {
            if !matches!(root, Expression::WithObject)
                && matches!(self.token().kind, TokenKind::Punctuation('.' | '!'))
            {
                let separator = self.token().range;
                let previous = self.tokens[self.offset - 1].range;
                if previous.line == separator.line && previous.end != separator.start {
                    // A spaced With expression can be the first argument of a bare call.
                    if bare_call && !self.with_paths.is_empty() {
                        break;
                    }
                    return Err(self.error("Unexpected whitespace before VBA member access"));
                }
            }
            if self.eat_punctuation('.') {
                if let TokenKind::Foreign(text) = self.token().kind {
                    self.offset += 1;
                    root = Expression::Member {
                        object: Box::new(root),
                        name: "evaluate".into(),
                        arguments: vec![Expression::Text(text.into())],
                    };
                } else {
                    let name = self.name()?;
                    let arguments = if self.eat_punctuation('(') {
                        self.arguments(')', depth + 1, input_function_name(&name))?
                    } else {
                        Vec::new()
                    };
                    root = Expression::Member {
                        object: Box::new(root),
                        name,
                        arguments,
                    };
                }
            } else if self.token().kind == TokenKind::Punctuation('!') {
                let key = self.dictionary_key(matches!(root, Expression::WithObject))?;
                root = Expression::Index(Box::new(root), vec![Expression::Text(key)]);
            } else if self.eat_punctuation('(') {
                let indexes = self.arguments(')', depth + 1, false)?;
                root = Expression::Index(Box::new(root), indexes);
            } else {
                break;
            }
            members += 1;
            if members > 64 {
                return Err(self.error("Too many VBA member or index accesses"));
            }
        }
        Ok(root)
    }

    fn dictionary_key(&mut self, implicit: bool) -> Result<String, SourceError> {
        let separator = self.token().range;
        let continued_before = if implicit {
            false
        } else {
            let previous = self.tokens[self.offset - 1].range;
            if previous.line == separator.line && previous.end != separator.start {
                return Err(self.error("Unexpected whitespace before VBA dictionary access"));
            }
            previous.line < separator.line
        };
        self.offset += 1;
        let token = self.token();
        let TokenKind::Word(key) = token.kind else {
            return Err(self.error("Expected a VBA dictionary key"));
        };
        let separated = if separator.line == token.range.line {
            separator.end != token.range.start
        } else {
            !continued_before
        };
        if !implicit && separated {
            return Err(self.error("Unexpected whitespace after VBA dictionary access"));
        }
        let key = key
            .strip_prefix('[')
            .and_then(|key| key.strip_suffix(']'))
            .unwrap_or_else(|| Type::identifier_suffix(key).0)
            .to_owned();
        self.offset += 1;
        Ok(key)
    }

    fn with_object(&self) -> Result<Expression, SourceError> {
        if self.with_paths.is_empty() {
            return Err(self.error("Unqualified member requires a With block"));
        }
        Ok(Expression::WithObject)
    }

    fn type_of_path(&self, mut expression: &Expression) -> Option<TypeOfPath> {
        let mut members = Vec::new();
        let mut path = loop {
            match expression {
                Expression::Member {
                    object,
                    name,
                    arguments,
                } => {
                    members.push((name.clone(), !arguments.is_empty()));
                    expression = object;
                }
                Expression::Group(inner) => expression = inner,
                Expression::Name(name) => break vec![(name.clone(), false)],
                Expression::Call(name, arguments) => {
                    break vec![(name.clone(), !arguments.is_empty())];
                }
                Expression::WithObject => break self.with_paths.last()?.clone()?,
                _ => return None,
            }
        };
        path.extend(members.into_iter().rev());
        Some(path)
    }

    fn expression(&mut self, minimum: u8, depth: u8) -> Result<Expression, SourceError> {
        if depth >= 64 {
            return Err(self.error("VBA expression is nested too deeply"));
        }
        let next = self.token().kind.clone();
        let mut left = match next {
            TokenKind::Number(value) => {
                self.offset += 1;
                Expression::Number(value.into())
            }
            TokenKind::Operator("&") if let Some(digits) = self.bare_octal_digits() => {
                self.offset += 2;
                Expression::Number(format!("&O{digits}"))
            }
            TokenKind::Text(value) => {
                self.offset += 1;
                Expression::Text(value)
            }
            TokenKind::Operator("+" | "-") => {
                let operator = if next == TokenKind::Operator("-") {
                    Unary::Negate
                } else {
                    Unary::Keep
                };
                self.offset += 1;
                Expression::Unary(operator, Box::new(self.expression(80, depth + 1)?))
            }
            TokenKind::Word(word) if word.eq_ignore_ascii_case("Not") => {
                self.offset += 1;
                Expression::Unary(Unary::Not, Box::new(self.expression(27, depth + 1)?))
            }
            TokenKind::Word(word) if word.eq_ignore_ascii_case("New") => {
                self.offset += 1;
                let mut range = self.token().range;
                let mut name = self.name()?;
                if self.eat_punctuation('.') {
                    name.push('.');
                    name.push_str(&self.name()?);
                }
                range.end = self.tokens[self.offset - 1].range.end;
                self.expression_classes.push((name.clone(), range));
                Expression::New(name)
            }
            TokenKind::Word(word) if word.eq_ignore_ascii_case("TypeOf") => {
                self.offset += 1;
                // The comparison's Is separates the object from the type name.
                let mut range = self.token().range;
                let object = self.expression(31, depth + 1)?;
                range.end = self.tokens[self.offset - 1].range.end;
                self.word("Is")?;
                let mut type_range = self.token().range;
                let kind = self.type_spec()?;
                type_range.end = self.tokens[self.offset - 1].range.end;
                match &kind {
                    Type::Class(name) => self.expression_classes.push((name.clone(), type_range)),
                    Type::Object | Type::Record(_) => {}
                    _ => {
                        return Err(SourceError {
                            range: type_range,
                            message: "TypeOf Is requires an object or user-defined type".into(),
                        });
                    }
                }
                let mut operand = &object;
                while let Expression::Group(inner) = operand {
                    operand = inner;
                }
                match operand {
                    Expression::Number(_)
                    | Expression::Text(_)
                    | Expression::Date(_)
                    | Expression::Unary(..)
                    | Expression::Binary(..)
                    | Expression::TypeOf(..) => {
                        return Err(SourceError {
                            range,
                            message: TYPE_OF_OPERAND.into(),
                        });
                    }
                    _ => {
                        if let Some(mut path) = self.type_of_path(operand)
                            && let Some((name, indexed)) = path.pop()
                        {
                            let mut remaining = path.into_iter();
                            let (receiver, receiver_indexed) = remaining
                                .next()
                                .map_or((None, false), |(name, indexed)| (Some(name), indexed));
                            self.operands.type_of.push(TypeOfOperand {
                                receiver,
                                receiver_indexed,
                                intermediate: remaining.collect(),
                                name,
                                indexed,
                                range,
                            });
                        }
                    }
                }
                Expression::TypeOf(Box::new(object), kind)
            }
            TokenKind::Word(_) => {
                let name = self.referenced_name()?;
                if self.eat_punctuation('(') {
                    let arguments = self.arguments(')', depth, input_function_name(&name))?;
                    Expression::Call(name, arguments)
                } else {
                    Expression::Name(name)
                }
            }
            TokenKind::Foreign(text) => {
                self.offset += 1;
                Expression::Call("evaluate".into(), vec![Expression::Text(text.into())])
            }
            TokenKind::Date(text) => {
                let serial =
                    crate::date::parse(text).map_err(|(_, message)| self.error(message))?;
                self.offset += 1;
                Expression::Date(serial)
            }
            TokenKind::Punctuation('.' | '!') => self.with_object()?,
            TokenKind::Punctuation('(') => {
                self.offset += 1;
                let value = self.expression(0, depth + 1)?;
                self.punctuation(')')?;
                Expression::Group(Box::new(value))
            }
            _ => return Err(self.error("Expected a VBA expression")),
        };
        left = self.member_tail(left, depth, false)?;
        let mut operations = 0;
        while let Some((operation, power, count)) = self
            .split_comparison()
            .map(|operator| (operator, 30, 2))
            .or_else(|| {
                precedence(&self.token().kind).map(|(operator, power)| (operator, power, 1))
            })
        {
            if power < minimum {
                break;
            }
            operations += 1;
            if operations > 128 {
                return Err(self.error("Too many operators in one VBA expression"));
            }
            self.offset += count;
            let right = self.expression(power + 1, depth + 1)?;
            left = Expression::Binary(operation, Box::new(left), Box::new(right));
        }
        Ok(left)
    }
}

pub(crate) fn enum_member<'a>(
    enums: &'a BTreeMap<String, BTreeMap<String, Value>>,
    name: &str,
) -> Option<&'a Value> {
    if let Some((enumeration, member)) = name.split_once('.') {
        return enums.get(enumeration)?.get(member);
    }
    let mut values = enums.values().filter_map(|members| members.get(name));
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

struct ConstantEnvironment<'a> {
    regional: &'a crate::regional::Regional,
    text: Option<&'a crate::collation::TextCollator>,
    allow_intrinsics: bool,
    project_enum_types: &'a BTreeSet<String>,
}

#[derive(Clone)]
struct ConstantValue {
    kind: Type,
    value: Value,
}

impl ConstantValue {
    fn from_value(value: Value) -> Self {
        let kind = match value {
            Value::Byte(_) => Type::Byte,
            Value::Integer(_) => Type::Integer,
            Value::Long(_) => Type::Long,
            Value::LongLong(_) => Type::LongLong,
            Value::Single(_) => Type::Single,
            Value::Double(_) => Type::Double,
            Value::Currency(_) => Type::Currency,
            Value::Date(_) => Type::Date,
            Value::Boolean(_) => Type::Boolean,
            Value::Text(_) | Value::Utf16(_) | Value::ByteString(_) => Type::String,
            _ => Type::Variant,
        };
        Self { kind, value }
    }

    fn operation(value: Value, variant: bool) -> Self {
        if variant {
            Self {
                kind: Type::Variant,
                value,
            }
        } else {
            Self::from_value(value)
        }
    }
}

fn constant_value(
    expression: &Expression,
    environment: &ConstantEnvironment<'_>,
    resolve: &impl Fn(&str) -> Result<Option<ConstantValue>, &'static str>,
) -> Result<ConstantValue, &'static str> {
    let evaluate = |expression| constant_value(expression, environment, resolve);
    let from_value = |value| Ok(ConstantValue::from_value(value));
    let constant = match expression {
        Expression::Date(serial) => from_value(Value::Date(*serial)),
        Expression::Number(value) => literal(value)
            .map(ConstantValue::from_value)
            .map_err(|(_, message)| message),
        Expression::Text(value) => from_value(Value::Text(value.clone())),
        Expression::Name(name) if name == "true" => from_value(Value::Boolean(true)),
        Expression::Name(name) if name == "false" => from_value(Value::Boolean(false)),
        Expression::Name(name) if name == "nothing" => from_value(Value::Nothing),
        Expression::Name(name) if name == "empty" => from_value(Value::Empty),
        Expression::Name(name) if name == "null" => from_value(Value::Null),
        Expression::Name(name) => resolve(name)?
            .or_else(|| crate::value::builtin_constant(name).map(ConstantValue::from_value))
            .ok_or("Unknown VBA constant"),
        Expression::Member {
            object,
            name,
            arguments,
        } if arguments.is_empty() => {
            let value = match object.as_ref() {
                Expression::Name(enumeration) => resolve(&format!("{enumeration}.{name}"))?
                    .or_else(|| {
                        let constant = if enumeration == "vba" {
                            crate::value::builtin_constant(name)
                        } else if !environment.project_enum_types.contains(enumeration) {
                            crate::value::builtin_qualified_constant(enumeration, name)
                        } else {
                            None
                        };
                        constant.map(ConstantValue::from_value)
                    }),
                Expression::Member {
                    object: library,
                    name: enumeration,
                    arguments,
                } if arguments.is_empty()
                    && let Expression::Name(library) = library.as_ref() =>
                {
                    resolve(&format!("{library}.{enumeration}.{name}"))?.or_else(|| {
                        (library == "vba")
                            .then(|| crate::value::builtin_qualified_constant(enumeration, name))
                            .flatten()
                            .map(ConstantValue::from_value)
                    })
                }
                _ => return Err("Expected a VBA enumeration"),
            };
            value.ok_or("Unknown qualified VBA constant")
        }
        Expression::Group(inner) => evaluate(inner),
        Expression::Unary(op, inner) => {
            let operand = evaluate(inner)?;
            let variant = operand.kind == Type::Variant;
            let value = environment
                .regional
                .unary(*op, operand.value, variant)
                .map_err(|(_, message)| message)?;
            Ok(ConstantValue::operation(value, variant))
        }
        Expression::Binary(Binary::Is, left, right) if environment.allow_intrinsics => {
            match (evaluate(left)?.value, evaluate(right)?.value) {
                (Value::Nothing, Value::Nothing) => from_value(Value::Boolean(true)),
                _ => Err("The Is operator requires object references"),
            }
        }
        Expression::Binary(Binary::Is, ..) => {
            Err("The Is operator is unavailable in a Const declaration")
        }
        Expression::Binary(op, left, right) => {
            let left = evaluate(left)?;
            let right = evaluate(right)?;
            let variants = [left.kind == Type::Variant, right.kind == Type::Variant];
            let (left, right) = environment
                .regional
                .prepare_binary(*op, left.value, right.value, variants)
                .map_err(|(_, message)| message)?;
            let value = left
                .binary_with_variant(*op, right, variants, environment.text)
                .map_err(|(_, message)| message)?;
            Ok(ConstantValue::operation(value, variants[0] || variants[1]))
        }
        Expression::Call(name, arguments) if environment.allow_intrinsics => {
            let [argument] = arguments.as_slice() else {
                return Err("Expected one argument for a VBA constant intrinsic");
            };
            crate::conditional::evaluate_constant_intrinsic(
                name,
                evaluate(argument)?.value,
                environment.regional,
            )
            .map(|value| {
                ConstantValue::operation(
                    value,
                    matches!(
                        name.as_str(),
                        "cvar" | "int" | "fix" | "abs" | "sgn" | "len" | "lenb"
                    ),
                )
            })
            .map_err(|(number, message)| {
                if number == 5 {
                    "Expected a VBA constant intrinsic"
                } else {
                    message
                }
            })
        }
        _ => Err("Expected a VBA constant expression"),
    }?;
    if constant.value.is_string() && constant.value.string_byte_len() > crate::value::MAX_TEXT_BYTES
    {
        return Err("VBA constant string exceeds the size limit");
    }
    Ok(constant)
}

fn precedence(token: &TokenKind<'_>) -> Option<(Binary, u8)> {
    let entry = match token {
        TokenKind::Operator("^") => (Binary::Power, 90),
        TokenKind::Operator("*") => (Binary::Multiply, 70),
        TokenKind::Operator("/") => (Binary::Divide, 70),
        TokenKind::Operator("\\") => (Binary::IntegerDivide, 65),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Mod") => (Binary::Mod, 60),
        TokenKind::Operator("+") => (Binary::Add, 50),
        TokenKind::Operator("-") => (Binary::Subtract, 50),
        TokenKind::Operator("&") => (Binary::Concat, 45),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Is") => (Binary::Is, 30),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Like") => (Binary::Like, 30),
        TokenKind::Operator("=") => (Binary::Equal, 30),
        TokenKind::Operator("<>") => (Binary::NotEqual, 30),
        TokenKind::Operator("<") => (Binary::Less, 30),
        TokenKind::Operator("<=") => (Binary::LessEqual, 30),
        TokenKind::Operator(">") => (Binary::Greater, 30),
        TokenKind::Operator(">=") => (Binary::GreaterEqual, 30),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("And") => (Binary::And, 25),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Or") => (Binary::Or, 20),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Xor") => (Binary::Xor, 15),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Eqv") => (Binary::Eqv, 14),
        TokenKind::Word(name) if name.eq_ignore_ascii_case("Imp") => (Binary::Imp, 13),
        _ => return None,
    };
    Some(entry)
}

fn matching_property_signatures(first: &Procedure, second: &Procedure) -> bool {
    fn indexes(procedure: &Procedure) -> &[Parameter] {
        let has_value = matches!(
            procedure.property,
            Some(PropertyKind::Let | PropertyKind::Set)
        );
        &procedure.parameters[..procedure.parameters.len() - usize::from(has_value)]
    }

    let first_indexes = indexes(first);
    let second_indexes = indexes(second);
    if first_indexes.len() != second_indexes.len()
        || !first_indexes
            .iter()
            .zip(second_indexes)
            .all(|(left, right)| {
                left.declaration.name == right.declaration.name
                    && left.declaration.kind == right.declaration.kind
                    && left.by_value == right.by_value
                    && left.default.is_some() == right.default.is_some()
            })
        || first.param_array.as_ref().map(|param| &param.name)
            != second.param_array.as_ref().map(|param| &param.name)
    {
        return false;
    }

    match (first.property, second.property) {
        (Some(PropertyKind::Get), Some(PropertyKind::Let)) => {
            first.returns.as_ref()
                == second
                    .parameters
                    .last()
                    .map(|param| &param.declaration.kind)
        }
        (Some(PropertyKind::Let), Some(PropertyKind::Get)) => {
            second.returns.as_ref() == first.parameters.last().map(|param| &param.declaration.kind)
        }
        _ => true,
    }
}

/// Nested blocks with runtime support for label entry.
fn validate_event_calls(
    statements: &[Statement],
    events: &BTreeMap<String, Vec<Parameter>>,
) -> Result<(), SourceError> {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for statement in statements {
        if let Instruction::RaiseEvent(name, arguments) = &statement.kind {
            let error = |message| SourceError { range: statement.range, message };
            let parameters = events.get(name)
                .ok_or_else(|| error(format!("Event is not declared: {name}")))?;
            if parameters.len() != arguments.len() || arguments.iter().any(|argument| {
                matches!(argument, Expression::NamedArgument(..) | Expression::Omitted)
            }) {
                return Err(error(format!("Wrong positional arguments for event {name}")));
            }
        }
        for body in branch_bodies(&statement.kind) {
            validate_event_calls(body, events)?;
        }
    }
    Ok(())
}

pub(crate) fn branch_bodies(instruction: &Instruction) -> impl Iterator<Item = &[Statement]> {
    let (arms, cases, otherwise) = match instruction {
        Instruction::Branch { arms, otherwise } => (arms.as_slice(), &[][..], Some(otherwise)),
        Instruction::Select {
            cases, otherwise, ..
        } => (&[][..], cases.as_slice(), Some(otherwise)),
        Instruction::Loop { body, .. }
        | Instruction::For { body, .. }
        | Instruction::ForEach { body, .. }
        | Instruction::With { body, .. } => (&[][..], &[][..], Some(body)),
        _ => (&[][..], &[][..], None),
    };
    arms.iter()
        .map(|arm| arm.body.as_slice())
        .chain(cases.iter().map(|arm| arm.body.as_slice()))
        .chain(otherwise.map(Vec::as_slice))
}

const TYPE_OF_OPERAND: &str = "TypeOf requires an object, user-defined type, or Variant expression";

enum TypeOfOwner<'a> {
    Module(&'a ModuleCode, bool),
    Record(&'a RecordType),
}

impl<'a> TypeOfOwner<'a> {
    fn member(&self, name: &str, indexed: bool) -> (Option<&'a Type>, bool) {
        let (name, _) = Type::identifier_suffix(name);
        match self {
            Self::Module(module, public_only) => {
                declared_type_of_member(module, name, indexed, *public_only)
            }
            Self::Record(record) => (
                record
                    .field(name)
                    .map(|(_, kind)| type_of_indexed_variable(kind, indexed)),
                false,
            ),
        }
    }
}

enum TypeOfResolution<'a> {
    Known(Option<&'a Type>, bool),
    LinkClass(&'a str, usize),
    Dynamic,
}

fn resolve_type_of_members<'a>(
    mut owner: TypeOfOwner<'a>,
    operand: &TypeOfOperand,
    find_class: impl Fn(&str) -> Option<TypeOfOwner<'a>>,
) -> TypeOfResolution<'a> {
    for (index, (name, indexed)) in operand.intermediate.iter().enumerate() {
        owner = match owner.member(name, *indexed).0 {
            Some(Type::Record(record)) => TypeOfOwner::Record(record),
            Some(Type::Class(class)) => {
                let Some(next) = find_class(class) else {
                    return TypeOfResolution::LinkClass(class, index + 1);
                };
                next
            }
            _ => return TypeOfResolution::Dynamic,
        };
    }
    let (kind, constant) = owner.member(&operand.name, operand.indexed);
    TypeOfResolution::Known(kind, constant)
}

fn declared_type_of_member<'a>(
    module: &'a ModuleCode,
    name: &str,
    indexed: bool,
    public_only: bool,
) -> (Option<&'a Type>, bool) {
    if let Some(field) = module
        .declarations
        .iter()
        .find(|field| field.name == name && (field.public || !public_only))
    {
        return (
            Some(type_of_indexed_variable(&field.kind, indexed)),
            field.constant.is_some(),
        );
    }
    (
        type_of_procedure_result(module, name, indexed, public_only),
        false,
    )
}

fn type_of_procedure_result<'a>(
    module: &'a ModuleCode,
    name: &str,
    indexed: bool,
    public_only: bool,
) -> Option<&'a Type> {
    module.procedures.iter().find_map(|callee| {
        if callee.name != name || (public_only && callee.private) {
            return None;
        }
        let kind = callee.returns.as_ref()?;
        let index_result = indexed && callee.parameters.is_empty() && callee.param_array.is_none();
        Some(type_of_indexed_variable(kind, index_result))
    })
}

fn type_of_indexed_variable(kind: &Type, indexed: bool) -> &Type {
    match kind {
        Type::Array(element, _) if indexed => element.as_ref(),
        _ => kind,
    }
}

fn check_type_of_operand(
    kind: Option<&Type>,
    constant: bool,
    range: SourceRange,
) -> Result<(), SourceError> {
    if constant
        || kind.is_some_and(|kind| {
            !matches!(kind, Type::Object | Type::Class(_) | Type::Record(_) | Type::Variant)
        })
    {
        return Err(SourceError {
            range,
            message: TYPE_OF_OPERAND.into(),
        });
    }
    Ok(())
}

fn validate_procedure_bindings(
    procedure: &Procedure,
    module: &ModuleCode,
    default_types: &DefaultTypes,
    operands: ProcedureOperands,
    external_operands: &mut Vec<(TypeOfReceiver, TypeOfOperand)>,
    is_external_constant: &impl Fn(&str) -> Result<bool, &'static str>,
) -> Result<(), SourceError> {
    fn collect<'a>(
        body: &'a [Statement],
        locals: &mut Vec<&'a Declaration>,
        loops: &mut Vec<(&'a str, Option<&'a Expression>, SourceRange)>,
    ) {
        // limit-ok: statement block nesting capped at 64 in syntax::block_depth
        for statement in body {
            match &statement.kind {
                Instruction::Declare { variables, .. } => {
                    locals.extend(variables);
                }
                Instruction::For { name, .. } => {
                    loops.push((name, None, statement.range));
                }
                Instruction::ForEach {
                    name, collection, ..
                } => {
                    loops.push((name, Some(collection), statement.range));
                }
                _ => {}
            }
            for branch in branch_bodies(&statement.kind) {
                collect(branch, locals, loops);
            }
        }
    }

    let mut locals = Vec::new();
    let mut loops = Vec::new();
    collect(&procedure.body, &mut locals, &mut loops);
    if loops.is_empty() && operands.type_of.is_empty() && operands.suffixes.is_empty() {
        return Ok(());
    }
    fn binding(var: &Declaration) -> (&str, (&Type, bool)) {
        (var.name.as_str(), (&var.kind, var.constant.is_some()))
    }
    let mut bindings: BTreeMap<&str, (&Type, bool)> = module
        .declarations
        .iter()
        .chain(
            procedure
                .parameters
                .iter()
                .map(|parameter| &parameter.declaration),
        )
        .chain(&procedure.param_array)
        .map(binding)
        .collect();
    if let Some(kind) = &procedure.returns {
        bindings.insert(&procedure.name, (kind, false));
    }
    bindings.extend(locals.into_iter().map(binding));
    for (name, suffix, range) in operands.suffixes {
        if let Some((declared, _)) = bindings.get(name.as_str())
            && !declared.matches_identifier_suffix(&suffix)
        {
            return Err(SourceError {
                range,
                message: format!("Type-declaration character does not match {name}"),
            });
        }
    }
    for mut operand in operands.type_of {
        let (name, suffix) = Type::identifier_suffix(&operand.name);
        let (kind, constant) = if let Some(receiver) = operand.receiver.as_deref() {
            let (receiver, suffix) = Type::identifier_suffix(receiver);
            let current_module = module.name.as_deref();
            let module_matches =
                |name: &str| current_module.is_some_and(|module| module.eq_ignore_ascii_case(name));
            let root_kind = bindings.get(receiver)
                .map(|(kind, _)| type_of_indexed_variable(kind, operand.receiver_indexed))
                .or_else(|| {
                    type_of_procedure_result(module, receiver, operand.receiver_indexed, false)
                });
            let owner = match root_kind {
                _ if receiver == "me" => TypeOfOwner::Module(module, false),
                Some(Type::Class(class)) if module_matches(class) => {
                    TypeOfOwner::Module(module, false)
                }
                Some(Type::Class(class)) => {
                    external_operands.push((TypeOfReceiver::Class(class.clone()), operand));
                    continue;
                }
                Some(Type::Record(record)) => TypeOfOwner::Record(record),
                None if suffix.is_some() => continue,
                None if module_matches(receiver) => TypeOfOwner::Module(module, false),
                None if !module
                    .procedures
                    .iter()
                    .any(|procedure| procedure.name == receiver) =>
                {
                    external_operands.push((TypeOfReceiver::Project, operand));
                    continue;
                }
                _ => continue,
            };
            match resolve_type_of_members(owner, &operand, |class| {
                module_matches(class).then_some(TypeOfOwner::Module(module, false))
            }) {
                TypeOfResolution::Known(kind, constant) => (kind, constant),
                TypeOfResolution::LinkClass(class, consumed) => {
                    operand.intermediate.drain(..consumed);
                    external_operands.push((TypeOfReceiver::Class(class.into()), operand));
                    continue;
                }
                TypeOfResolution::Dynamic => continue,
            }
        } else if let Some(&(kind, constant)) = bindings.get(name) {
            (
                Some(type_of_indexed_variable(kind, operand.indexed)),
                constant,
            )
        } else {
            let constant = !operand.indexed
                && is_external_constant(name).map_err(|message| SourceError {
                    range: operand.range,
                    message: message.into(),
                })?;
            let kind = suffix
                .as_ref()
                .or_else(|| type_of_procedure_result(module, name, operand.indexed, false));
            if !constant
                && kind.is_none()
                && !module
                    .procedures
                    .iter()
                    .any(|procedure| procedure.name == name)
            {
                external_operands.push((TypeOfReceiver::Project, operand));
                continue;
            }
            (kind, constant)
        };
        check_type_of_operand(kind, constant, operand.range)?;
    }
    for (name, collection, range) in loops {
        let (name, suffix) = Type::identifier_suffix(name);
        let bound = bindings.get(name).copied();
        let read_only = match bound {
            Some((_, read_only)) => read_only,
            None => is_external_constant(name).map_err(|message| SourceError {
                range,
                message: message.into(),
            })?,
        };
        if read_only {
            return Err(SourceError {
                range,
                message: "For control variable must be writable".into(),
            });
        }
        let kind = bound
            .map(|(kind, _)| kind.clone())
            .or(suffix)
            .unwrap_or_else(|| default_types.for_name(name));
        if kind == Type::Variant {
            continue;
        }
        let Some(mut collection) = collection else {
            if !matches!(
                kind,
                Type::Byte
                    | Type::Integer
                    | Type::Long
                    | Type::LongLong
                    | Type::Single
                    | Type::Double
                    | Type::Currency
                    | Type::Date
            ) {
                return Err(SourceError {
                    range,
                    message: "For control variable must be numeric or Variant".into(),
                });
            }
            continue;
        };
        while let Expression::Group(inner) = collection {
            collection = inner;
        }
        let is_array = matches!(
            collection,
            Expression::Name(name)
                if matches!(bindings.get(Type::identifier_suffix(name).0), Some((Type::Array(..), _)))
        );
        let message = if is_array {
            "For Each control variable on arrays must be Variant"
        } else if !matches!(kind, Type::Object | Type::Class(_)) {
            "For Each control variable must be Variant or Object"
        } else {
            continue;
        };
        return Err(SourceError {
            range,
            message: message.into(),
        });
    }
    Ok(())
}

fn branch_labels<'a>(body: &'a [Statement], labels: &mut BTreeSet<&'a str>) {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for statement in body {
        if let Instruction::Label(label) = &statement.kind {
            labels.insert(label);
        }
        for branch in branch_bodies(&statement.kind) {
            branch_labels(branch, labels);
        }
    }
}

fn collect_numbered_lines(body: &[Statement], numbered_lines: &mut Vec<(usize, i32)>) {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for statement in body {
        if let Instruction::Label(label) = &statement.kind
            && let Ok(number) = label.parse()
        {
            numbered_lines.push((statement.range.start, number));
        }
        for branch in branch_bodies(&statement.kind) {
            collect_numbered_lines(branch, numbered_lines);
        }
    }
}

fn validate_labels<'a>(
    body: &'a [Statement],
    ancestors: &mut Vec<BTreeSet<&'a str>>,
    declared: &mut BTreeSet<&'a str>,
) -> Result<(), SourceError> {
    // limit-ok: statement block nesting capped at 64 in syntax::block_depth
    for statement in body {
        if let Instruction::Label(label) = &statement.kind
            && !declared.insert(label.as_str())
        {
            return Err(SourceError {
                range: statement.range,
                message: format!("Duplicate VBA label: {label}"),
            });
        }
    }
    let mut reachable = BTreeSet::new();
    branch_labels(body, &mut reachable);
    ancestors.push(reachable);
    for statement in body {
        match &statement.kind {
            Instruction::GoTo(label)
                if !ancestors.iter().any(|block| block.contains(label.as_str())) =>
            {
                return Err(SourceError {
                    range: statement.range,
                    message: format!(
                        "VBA jump target is not in this block or an enclosing block: {label}"
                    ),
                });
            }
            Instruction::GoSub(label) if !ancestors[0].contains(label.as_str()) => {
                return Err(SourceError {
                    range: statement.range,
                    message: format!("VBA GoSub target must be a label in the procedure: {label}"),
                });
            }
            Instruction::ComputedBranch {
                destinations,
                subroutine,
                ..
            } => {
                if let Some(label) = destinations.iter().find(|label| {
                    if *subroutine {
                        !ancestors[0].contains(label.as_str())
                    } else {
                        !ancestors.iter().any(|block| block.contains(label.as_str()))
                    }
                }) {
                    return Err(SourceError {
                        range: statement.range,
                        message: format!("Invalid VBA branch target: {label}"),
                    });
                }
            }
            Instruction::OnErrorGoTo(label) | Instruction::ResumeAt(label)
                if !ancestors[0].contains(label.as_str()) =>
            {
                return Err(SourceError {
                    range: statement.range,
                    message: format!(
                        "VBA error handler target must be a label in the procedure: {label}"
                    ),
                });
            }
            Instruction::Branch { arms, otherwise } => {
                for arm in arms {
                    validate_labels(&arm.body, ancestors, declared)?;
                }
                validate_labels(otherwise, ancestors, declared)?;
            }
            Instruction::Select {
                cases, otherwise, ..
            } => {
                for arm in cases {
                    validate_labels(&arm.body, ancestors, declared)?;
                }
                validate_labels(otherwise, ancestors, declared)?;
            }
            Instruction::With { body, .. }
            | Instruction::For { body, .. }
            | Instruction::ForEach { body, .. }
            | Instruction::Loop { body, .. } => {
                validate_labels(body, ancestors, declared)?;
            }
            _ => {}
        }
    }
    ancestors.pop();
    Ok(())
}

#[cfg(test)]
mod binding_tests {
    use super::parse_module;

    #[test]
    fn type_of_rejects_scalar_members_of_linked_classes_before_execution() {
        let receiver = parse_module(
            r#"
Public Count As Long
Public Item As Object
Public Function ReadText() As String
End Function
Public Function ReadItems() As Object()
End Function
"#,
        )
        .unwrap();
        let classes = [("Component", receiver)];
        for operand in ["peer.Count", "peer.ReadText()", "peer.ReadItems()"] {
            let source = format!(
                "Sub Run(peer As Component)\nIf TypeOf {operand} Is Object Then Stop\nEnd Sub"
            );
            let module = parse_module(&source).unwrap();
            let error = module.load_with_classes(&classes).err().unwrap();
            assert!(error.message.starts_with("TypeOf requires"));
            let range = error.range.unwrap();
            assert_eq!(&source[range.start..range.end], operand);
        }

        let module = parse_module(
            r#"
Sub Run(peer As Component, late As Object)
    If TypeOf peer.Item Is Object Then Stop
    If TypeOf peer.ReadItems(1) Is Object Then Stop
    If TypeOf late.Count Is Object Then Stop
End Sub
"#,
        )
        .unwrap();
        assert!(module.load_with_classes(&classes).is_ok());
    }

    #[test]
    fn type_of_checks_typed_chains_and_indexed_class_receivers() {
        let leaf = parse_module("Public Count As Integer\nPublic Item As Object").unwrap();
        let branch = parse_module("Public Child As Leaf\nPublic Children(1 To 2) As Leaf\nPublic Late As Object").unwrap();
        let classes = [("Branch", branch), ("Leaf", leaf)];
        for expression in ["peer.Child.Count", "peers(1).Children(1).Count", "GetPeer().Child.Count", "Me.Root.Child.Count"] {
            let source = format!("Public Root As Branch\nFunction GetPeer() As Branch\nEnd Function\nSub Check(peer As Branch)\nDim peers(1 To 2) As Branch\nIf TypeOf {expression} Is Object Then Stop\nEnd Sub");
            let entry = parse_module(&source).unwrap();
            let error = entry.load_with_classes(&classes).err().unwrap();
            let range = error.range.unwrap();
            assert_eq!(&source[range.start..range.end], expression);
            assert_eq!(error.message, super::TYPE_OF_OPERAND);
        }
        let entry = parse_module("Sub Check(peer As Branch)\nIf TypeOf peer.Child.Item Is Object Then Stop\nIf TypeOf peer.Late.Count Is Object Then Stop\nEnd Sub").unwrap();
        assert!(entry.load_with_classes(&classes).is_ok());
    }

    #[test]
    fn type_of_resolves_nested_record_fields_and_array_elements() {
        let declarations = "Private Type Leaf\n Count As Long\n Item As Object\nEnd Type\nPrivate Type Branch\n Children(1 To 2) As Leaf\nEnd Type";
        for expression in [
            "data.Children(1).Count",
            "rows(1).Children(2).Count",
            "data.Children",
        ] {
            let source = format!(
                "{declarations}\nSub Check(data As Branch)\nDim rows(1 To 2) As Branch\nIf TypeOf {expression} Is Object Then Stop\nEnd Sub"
            );
            let error = parse_module(&source).err().unwrap();
            assert_eq!(error.message, super::TYPE_OF_OPERAND);
            assert_eq!(&source[error.range.start..error.range.end], expression);
        }

        let source = format!(
            "{declarations}\nSub Check(data As Branch)\nIf TypeOf data.Children(1).Item Is Object Then Stop\nEnd Sub"
        );
        assert!(parse_module(&source).is_ok());
    }

    #[test]
    fn type_of_uses_nested_with_record_and_class_types() {
        let records = "Private Type Leaf\n Count As Long\nEnd Type\nPrivate Type Branch\n Children(1 To 2) As Leaf\nEnd Type\nSub Check(data As Branch)\nWith data\nWith .Children(1)\nIf TypeOf .Count Is Object Then Stop\nEnd With\nEnd With\nEnd Sub";
        let error = parse_module(records).err().unwrap();
        assert_eq!(error.message, super::TYPE_OF_OPERAND);
        assert_eq!(&records[error.range.start..error.range.end], ".Count");

        let source = "Sub Check(data As Branch)\nWith data\nWith .Child\nIf TypeOf .Count Is Object Then Stop\nEnd With\nEnd With\nEnd Sub";
        let classes = [
            ("Branch", parse_module("Public Child As Leaf").unwrap()),
            ("Leaf", parse_module("Public Count As Long").unwrap()),
        ];
        let error = parse_module(source)
            .unwrap()
            .load_with_classes(&classes)
            .err()
            .unwrap();
        let range = error.range.unwrap();
        assert_eq!(error.message, super::TYPE_OF_OPERAND);
        assert_eq!(&source[range.start..range.end], ".Count");
        let late_bound = source.replace("data As Branch", "data As Object");
        assert!(
            parse_module(&late_bound)
                .unwrap()
                .load_with_classes(&classes)
                .is_ok()
        );
    }

    #[test]
    fn type_of_links_record_members_returned_by_standard_modules() {
        let source = "Sub Run()\nDebug.Print 1 / 0\nEnd Sub\nSub Check()\nIf TypeOf Helpers.Root.Children(1).Count Is Object Then Stop\nEnd Sub";
        let helper = parse_module("Public Type Leaf\n Count As Long\nEnd Type\nPublic Type Branch\n Children(1 To 2) As Leaf\nEnd Type\nPublic Root As Branch").unwrap();
        let mut entry = parse_module(source).unwrap().load().unwrap();
        let mut project =
            std::collections::BTreeMap::from([("helpers".into(), helper.load().unwrap())]);
        let error = entry
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap_err();
        assert_eq!(error.message, super::TYPE_OF_OPERAND);
        let range = error.range.unwrap();
        assert_eq!(
            &source[range.start..range.end],
            "Helpers.Root.Children(1).Count"
        );
    }

    #[test]
    fn type_of_links_unqualified_module_fields_calls_and_chains_before_execution() {
        let declarations = "Option Private Module\nPublic Scalar As Long\nPublic Function Measure(index As Long) As Integer\nEnd Function\nPublic Function Entry(index As Long) As EntryClass\nEnd Function";
        let classes = [("EntryClass", parse_module("Public Count As Long").unwrap())];
        for expression in ["Scalar", "Measure(1)", "Entry(1).Count"] {
            let source = format!(
                "Sub Run()\nDebug.Print 1 / 0\nEnd Sub\nSub Check()\nIf TypeOf {expression} Is Object Then Stop\nEnd Sub"
            );
            let mut entry = parse_module(&source)
                .unwrap()
                .load_with_classes(&classes)
                .unwrap();
            let helper = parse_module(declarations)
                .unwrap()
                .load_with_classes(&classes)
                .unwrap();
            assert!(!helper.has_public_callable("Measure"));
            let mut modules = std::collections::BTreeMap::from([("helpers".into(), helper)]);
            let error = entry
                .invoke_with_project("Run", &[], &mut modules, &mut crate::host::NoHost)
                .unwrap_err();
            let range = error.range.unwrap();
            assert_eq!(error.message, super::TYPE_OF_OPERAND);
            assert_eq!(&source[range.start..range.end], expression);
        }
    }

    #[test]
    fn type_of_reports_ambiguous_project_members_and_preserves_local_shadowing() {
        let source = "Sub Run()\nDebug.Print 99\nEnd Sub\nSub Check()\nIf TypeOf DuplicateValue Is Collection Then Stop\nEnd Sub";
        let first = parse_module("Option Private Module\nPublic DuplicateValue As Object")
            .unwrap()
            .load()
            .unwrap();
        let second = parse_module("Public Function DuplicateValue() As Collection\nEnd Function")
            .unwrap()
            .load()
            .unwrap();
        let mut project =
            std::collections::BTreeMap::from([("one".into(), first), ("two".into(), second)]);
        let mut entry = parse_module(source).unwrap().load().unwrap();
        let error = entry
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap_err();
        let range = error.range.unwrap();
        assert_eq!(
            error.message,
            "Ambiguous VBA project member: duplicatevalue"
        );
        assert_eq!(&source[range.start..range.end], "DuplicateValue");

        let shadow = source.replace("Sub Check()", "Sub Check(DuplicateValue As Collection)");
        let mut entry = parse_module(&shadow).unwrap().load().unwrap();
        let result = entry
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["99"]);
    }

    #[test]
    fn type_of_uses_visible_project_objects_over_private_procedures() {
        let caller = "Sub Run()\nSet Content = New Collection\nDebug.Print TypeOf Content Is Collection, TypeOf Item() Is Collection\nEnd Sub";
        let helpers = "Option Private Module\nPublic Content As Object\nPublic Function Item() As Collection\nSet Item = New Collection\nEnd Function";
        let hidden = "Private Function Item() As Long\nEnd Function";
        let mut entry = parse_module(caller).unwrap().load().unwrap();
        let mut project = std::collections::BTreeMap::from([
            (
                "helpers".into(),
                parse_module(helpers).unwrap().load().unwrap(),
            ),
            (
                "hidden".into(),
                parse_module(hidden).unwrap().load().unwrap(),
            ),
        ]);
        let result = entry
            .invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap();
        assert_eq!(result.immediate_output, ["True\tTrue"]);
    }

    #[test]
    fn type_of_links_standard_module_results_before_entry_executes() {
        let source = "Sub Run()\nDebug.Print 1 / 0\nEnd Sub\nSub Check()\nIf TypeOf Helpers.Root.Child Is Object Then Stop\nEnd Sub";
        let root = parse_module("Public Child As Integer").unwrap();
        let classes = [("Branch", root)];
        let mut entry = parse_module(source).unwrap().load_with_classes(&classes).unwrap();
        let helpers = parse_module("Public Function Root() As Branch\nEnd Function").unwrap()
            .load_with_classes(&classes).unwrap();
        let mut project = std::collections::BTreeMap::from([("helpers".into(), helpers)]);
        let error = entry.invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost).unwrap_err();
        assert_eq!(error.message, super::TYPE_OF_OPERAND);
        let range = error.range.unwrap();
        assert_eq!(&source[range.start..range.end], "Helpers.Root.Child");
    }

    #[test]
    fn type_of_checks_standard_module_operands_in_uninstantiated_classes() {
        let source = "Sub Check()\nIf TypeOf Helpers.Count Is Object Then Stop\nEnd Sub";
        let classes = [("Unused", parse_module(source).unwrap())];
        let mut entry = parse_module("Sub Run()\nDebug.Print 1 / 0\nEnd Sub")
            .unwrap().load_with_classes(&classes).unwrap();
        let helpers = parse_module("Public Count As Long").unwrap().load().unwrap();
        let mut project = std::collections::BTreeMap::from([("helpers".into(), helpers)]);
        let error = entry.invoke_with_project("Run", &[], &mut project, &mut crate::host::NoHost)
            .unwrap_err();
        assert_eq!(error.message, super::TYPE_OF_OPERAND);
        let range = error.range.unwrap();
        assert_eq!(&source[range.start..range.end], "Helpers.Count");
    }

    #[test]
    fn type_of_resolves_members_on_known_current_module_receivers() {
        for operand in [
            "Me.Count",
            "Component.Count",
            "peer.Count",
            "Me.ReadCount()",
        ] {
            let source = format!(
                r#"Attribute VB_Name = "Component"
Private Count As Long
Sub Run(peer As Component)
    Dim Count As Object
    If TypeOf {operand} Is Object Then Stop
End Sub
Private Function ReadCount() As Long
End Function
"#
            );
            let error = parse_module(&source).unwrap_err();
            assert!(error.message.starts_with("TypeOf requires"));
            assert_eq!(&source[error.range.start..error.range.end], operand);
        }
        let source = r#"Attribute VB_Name = "Component"
Private Count As Long
Private Item As Object
Sub Run(Component As Object)
    If TypeOf Component.Count Is Object Then Stop
    If TypeOf Me.Item Is Object Then Stop
End Sub
"#;
        assert!(parse_module(source).is_ok());
    }

    #[test]
    fn type_of_resolves_local_procedure_results_before_execution() {
        for (operand, callee) in [
            ("ReadNumber()", "Function ReadNumber() As Long\nEnd Function"),
            ("ReadCount", "Property Get ReadCount() As Integer\nEnd Property"),
            ("ReadText(1)", "Function ReadText(ByVal i As Long) As String\nEnd Function"),
            ("ReadObjects(1)", "Function ReadObjects(ByVal i As Long) As Object()\nEnd Function"),
        ] {
            let source = format!("Sub Run()\nIf TypeOf {operand} Is Object Then Stop\nEnd Sub\n{callee}");
            let error = parse_module(&source).unwrap_err();
            assert!(error.message.starts_with("TypeOf requires"), "{source}");
            assert_eq!(&source[error.range.start..error.range.end], operand);
        }
        let source = r#"
Sub Run()
    Dim values(1 To 2) As Object
    If TypeOf values(1) Is Object Then Stop
    If TypeOf ReadObject() Is Object Then Stop
    If TypeOf ReadValue() Is Object Then Stop
    If TypeOf ReadLateBound() Is Object Then Stop
    If TypeOf ReadObjects(1) Is Object Then Stop
End Sub
Function ReadObjects() As Object()
End Function
Function ReadObject() As Object
End Function
Function ReadValue() As Variant
End Function
"#;
        assert!(parse_module(source).is_ok());
    }
}
