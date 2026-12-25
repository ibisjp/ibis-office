// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! JSON wire protocol exchanged across the `ibis-vba-abi` C boundary between `ibis-office-xlsx`
//! and `ibis-vba-runtime`.

use serde::{Deserialize, Serialize};

/// Sandbox policy configured by the host before executing workbook macros.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SandboxConfig {
    /// Absolute path of the currently open workbook on disk (`None` if unsaved).
    pub workbook_path: Option<String>,
    /// True when the workbook is opened read-only.
    #[serde(default)]
    pub read_only: bool,
    /// True only if the user explicitly approved an external ADODB connection via InfoBar (D2).
    #[serde(default)]
    pub allow_external_adodb: bool,
    /// The extensions (lower case) of the book formats, which `Workbooks.Open` does not read as text. The app gives them from its one list of
    /// formats; none from an older app (then the first bytes of the file tell a book, `excel_host.rs`).
    #[serde(default)]
    pub book_extensions: Vec<String>,
    /// The extensions (lower case) of comma delimited text, from the same list.
    #[serde(default = "comma_extensions_of_an_older_app")]
    pub comma_extensions: Vec<String>,
}

/// What an app that does not say it means.
fn comma_extensions_of_an_older_app() -> Vec<String> {
    vec!["csv".to_owned()]
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            workbook_path: None,
            read_only: false,
            allow_external_adodb: false,
            book_extensions: Vec::new(),
            comma_extensions: comma_extensions_of_an_older_app(),
        }
    }
}

/// Scalar value stored in a worksheet cell across the FFI bridge.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "k", content = "v")]
#[derive(Default)]
pub enum CellValJson {
    #[default]
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}


/// Minimal snapshot of a single worksheet cell.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CellSnapshot {
    /// 0-based row index.
    pub row: u32,
    /// 0-based column index.
    pub col: u32,
    #[serde(default)]
    pub value: CellValJson,
    #[serde(default)]
    pub formula: Option<String>,
    #[serde(default)]
    pub array_formula: bool,
    #[serde(default)]
    pub dynamic_array: bool,
    /// If this cell is the anchor of a dynamic array spill, `(rows, cols)`.
    #[serde(default)]
    pub spill_size: Option<(u32, u32)>,
    #[serde(default)]
    pub number_format: Option<String>,
    #[serde(default)]
    pub bold: Option<bool>,
    #[serde(default)]
    pub italic: Option<bool>,
    #[serde(default)]
    pub font_name: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    /// RGB 0xRRGGBB.
    #[serde(default)]
    pub font_color: Option<u32>,
    /// RGB 0xRRGGBB.
    #[serde(default)]
    pub fill_color: Option<u32>,
    /// Excel `XlLineStyle` (e.g. `1` = xlContinuous, `-4142` = xlNone).
    #[serde(default)]
    pub border_style: Option<i32>,
    /// True by default in Excel (`protection/@locked`).
    #[serde(default = "default_true")]
    pub locked: bool,
    #[serde(default)]
    pub comment: Option<String>,
    #[serde(default)]
    pub threaded_comment: Option<String>,
    /// The cell has a formula the sheet hides (`formula` is none): it is not to be taken for a constant.
    #[serde(default)]
    pub formula_hidden: bool,
}

fn default_true() -> bool {
    true
}

/// Snapshot of an Excel Table (`ListObject`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TableSnapshot {
    pub name: String,
    pub r1: u32,
    pub c1: u32,
    pub r2: u32,
    pub c2: u32,
    #[serde(default = "default_true")]
    pub has_headers: bool,
    #[serde(default)]
    pub show_totals: bool,
}

/// Snapshot of a worksheet chart (`ChartObject`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ChartSnapshot {
    pub name: String,
    pub chart_type: i32,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub source_range: Option<String>,
    #[serde(default)]
    pub left: f64,
    #[serde(default)]
    pub top: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
}

/// Snapshot of a worksheet PivotTable.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PivotSnapshot {
    pub name: String,
    #[serde(default)]
    pub r1: u32,
    #[serde(default)]
    pub c1: u32,
    #[serde(default)]
    pub r2: u32,
    #[serde(default)]
    pub c2: u32,
    #[serde(default)]
    pub refreshed: bool,
}

/// Snapshot of a worksheet drawing shape.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ShapeSnapshot {
    pub name: String,
    #[serde(default)]
    pub shape_kind: i32,
    #[serde(default)]
    pub left: f64,
    #[serde(default)]
    pub top: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub text: String,
}

/// Snapshot of a worksheet's `PageSetup`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PageSetupSnapshot {
    /// 1 = xlPortrait, 2 = xlLandscape.
    #[serde(default = "default_one")]
    pub orientation: i32,
    /// 1 = Letter, 9 = A4.
    #[serde(default = "default_nine")]
    pub paper_size: i32,
    #[serde(default)]
    pub fit_wide: Option<i32>,
    #[serde(default)]
    pub fit_tall: Option<i32>,
    #[serde(default)]
    pub print_area: String,
    #[serde(default)]
    pub center_header: String,
    #[serde(default)]
    pub center_footer: String,
    #[serde(default = "default_margin")]
    pub left_margin: f64,
    #[serde(default = "default_margin")]
    pub right_margin: f64,
    #[serde(default = "default_margin")]
    pub top_margin: f64,
    #[serde(default = "default_margin")]
    pub bottom_margin: f64,
}

fn default_one() -> i32 {
    1
}
fn default_nine() -> i32 {
    9
}
fn default_margin() -> f64 {
    50.4
}

impl Default for PageSetupSnapshot {
    fn default() -> Self {
        Self {
            orientation: 1,
            paper_size: 9,
            fit_wide: None,
            fit_tall: None,
            print_area: String::new(),
            center_header: String::new(),
            center_footer: String::new(),
            left_margin: 50.4,
            right_margin: 50.4,
            top_margin: 54.0,
            bottom_margin: 54.0,
        }
    }
}

/// Snapshot of a defined name (`Workbook.Names` / `Worksheet.Names`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DefinedNameSnapshot {
    pub name: String,
    pub refers_to: String,
    #[serde(default)]
    pub scope_sheet: Option<String>,
}

/// Snapshot of one worksheet inside a workbook.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SheetSnapshot {
    pub name: String,
    #[serde(default)]
    pub code_name: String,
    /// -1 = xlSheetVisible, 0 = xlSheetHidden, 2 = xlSheetVeryHidden.
    #[serde(default = "default_visible")]
    pub visible: i32,
    /// Its contents were not read: only its name, place and state are known (#252).
    #[serde(default)]
    pub unread: bool,
    /// Not a worksheet (a chart sheet): one of `Sheets`, not of `Worksheets` (#252).
    #[serde(default)]
    pub other: bool,
    #[serde(default)]
    pub protected: bool,
    #[serde(default)]
    pub cells: Vec<CellSnapshot>,
    /// Merged rectangles `(r1, c1, r2, c2)` (0-based inclusive).
    #[serde(default)]
    pub merged: Vec<(u32, u32, u32, u32)>,
    #[serde(default)]
    pub tables: Vec<TableSnapshot>,
    #[serde(default)]
    pub auto_filter: Option<(u32, u32, u32, u32)>,
    #[serde(default)]
    pub charts: Vec<ChartSnapshot>,
    #[serde(default)]
    pub pivots: Vec<PivotSnapshot>,
    #[serde(default)]
    pub shapes: Vec<ShapeSnapshot>,
    #[serde(default)]
    pub page_setup: PageSetupSnapshot,
    #[serde(default)]
    pub hidden_rows: Vec<u32>,
    #[serde(default)]
    pub hidden_cols: Vec<u32>,
    /// The widths of the columns from A, in points (GitHub #252: `Range.Text` shows `#` for a number its column cannot hold); a column past
    /// the list is `default_column_width_pt` wide.
    #[serde(default)]
    pub column_widths_pt: Vec<f64>,
    #[serde(default)]
    pub default_column_width_pt: Option<f64>,
}

impl SheetSnapshot {
    /// An empty sheet that is shown (`default()` has `visible` 0, a hidden one).
    pub(crate) fn shown() -> Self {
        Self { visible: default_visible(), ..Self::default() }
    }
}

fn default_visible() -> i32 {
    -1
}

/// Complete workbook snapshot supplied by the host (or passed directly in standalone DLL tests).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorkbookSnapshot {
    pub name: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub active_sheet: usize,
    #[serde(default)]
    pub selection: (u32, u32, u32, u32),
    #[serde(default)]
    pub sheets: Vec<SheetSnapshot>,
    #[serde(default)]
    pub defined_names: Vec<DefinedNameSnapshot>,
    /// The font of a cell that names none (the Normal style's), and its size in points (#252, `Range.Text`).
    #[serde(default)]
    pub standard_font: Option<String>,
    #[serde(default)]
    pub standard_font_size: Option<f64>,
    /// The application's standard font and size (Excel's `Application.StandardFont`, `StandardFontSize`): what a book opened from a text
    /// file is in (#252).
    #[serde(default)]
    pub application_standard_font: Option<String>,
    #[serde(default)]
    pub application_standard_font_size: Option<f64>,
    /// The snapshot is of the editor's workbook, which the mutations are applied to: what the editor has no command for is refused as it is called,
    /// not left out (#252).
    #[serde(default)]
    pub applied_by_editor: bool,
    /// The code names are not known (the sheets are not as the file has them any more); `file_code_names` are those of the file.
    #[serde(default)]
    pub code_names_unknown: bool,
    #[serde(default)]
    pub file_code_names: Vec<String>,
}

/// Atomic mutation emitted by `ibis-vba-runtime` to be converted into `SheetCommand`s in one Undo step.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op")]
pub enum HostMutation {
    SetCellValue {
        sheet: String,
        row: u32,
        col: u32,
        value: CellValJson,
    },
    SetCellFormula {
        sheet: String,
        row: u32,
        col: u32,
        formula: String,
        #[serde(default)]
        array_range: Option<(u32, u32, u32, u32)>,
        #[serde(default)]
        dynamic_array: bool,
    },
    SetCellStyle {
        sheet: String,
        row: u32,
        col: u32,
        #[serde(default)]
        bold: Option<bool>,
        #[serde(default)]
        italic: Option<bool>,
        #[serde(default)]
        font_name: Option<String>,
        #[serde(default)]
        font_size: Option<f64>,
        #[serde(default)]
        font_color: Option<u32>,
        #[serde(default)]
        fill_color: Option<u32>,
        #[serde(default)]
        number_format: Option<String>,
        #[serde(default)]
        border_style: Option<i32>,
    },
    ClearCells {
        sheet: String,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
        contents: bool,
        formats: bool,
    },
    AddSheet {
        name: String,
        /// The sheet it is put before or after (neither: at the end).
        #[serde(default)]
        before: Option<String>,
        after: Option<String>,
    },
    RenameSheet {
        old_name: String,
        new_name: String,
    },
    DeleteSheet {
        name: String,
    },
    InsertRows {
        sheet: String,
        row: u32,
        count: u32,
    },
    DeleteRows {
        sheet: String,
        row: u32,
        count: u32,
    },
    InsertCols {
        sheet: String,
        col: u32,
        count: u32,
    },
    DeleteCols {
        sheet: String,
        col: u32,
        count: u32,
    },
    MergeCells {
        sheet: String,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
    },
    UnmergeCells {
        sheet: String,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
    },
    SetRowHidden {
        sheet: String,
        row: u32,
        hidden: bool,
    },
    SetColHidden {
        sheet: String,
        col: u32,
        hidden: bool,
    },
    SetSheetProtected {
        sheet: String,
        protected: bool,
    },
    SetDefinedName {
        name: String,
        refers_to: String,
        scope_sheet: Option<String>,
    },
    DeleteDefinedName {
        name: String,
        scope_sheet: Option<String>,
    },
    SetAutoFilter {
        sheet: String,
        range: Option<(u32, u32, u32, u32)>,
    },
    AddListObject {
        sheet: String,
        name: String,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
        has_headers: bool,
        show_totals: bool,
    },
    AddChart {
        sheet: String,
        name: String,
        chart_type: i32,
        title: Option<String>,
        source_range: Option<String>,
    },
    RefreshPivot {
        sheet: String,
        name: String,
    },
    AddShape {
        sheet: String,
        name: String,
        shape_kind: i32,
        left: f64,
        top: f64,
        width: f64,
        height: f64,
        text: String,
    },
    DeleteShape {
        sheet: String,
        name: String,
    },
    SetPageSetup {
        sheet: String,
        setup: PageSetupSnapshot,
    },
    SetComment {
        sheet: String,
        row: u32,
        col: u32,
        text: Option<String>,
        threaded: bool,
    },
    SetActiveSheet {
        sheet: String,
    },
}

/// Module specification for `OP_LOAD_MODULES`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModuleSpec {
    pub name: String,
    /// `"standard"`, `"class"`, `"workbook"`, `"worksheet"`.
    #[serde(default = "default_standard")]
    pub kind: String,
    pub source: String,
}

fn default_standard() -> String {
    "standard".to_owned()
}

/// Request payload for `OP_LOAD_MODULES`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoadModulesRequest {
    pub modules: Vec<ModuleSpec>,
}

/// Summary returned by `OP_LOAD_VBA_PROJECT` and `OP_LOAD_MODULES`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub modules: Vec<String>,
    pub has_workbook_open: bool,
    pub auto_open_module: Option<String>,
    pub auto_open_ambiguous: bool,
}

/// Request payload for `OP_RUN_WORKBOOK_MACRO`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RunMacroRequest {
    /// `"proc"` (invoke `proc_name`) or `"auto_open"` (run `Workbook_Open` then `Auto_Open`).
    #[serde(default = "default_proc_mode")]
    pub mode: String,
    #[serde(default)]
    pub proc_name: String,
    /// Optional explicit snapshot; if `None`, requested via `HOST_OP_GET_WORKBOOK_SNAPSHOT`.
    #[serde(default)]
    pub snapshot: Option<WorkbookSnapshot>,
    /// Optional per-call sandbox config override.
    #[serde(default)]
    pub sandbox: Option<SandboxConfig>,
    /// If true, include the updated `WorkbookSnapshot` in the response for inspection/tests.
    #[serde(default)]
    pub return_snapshot: bool,
}

fn default_proc_mode() -> String {
    "proc".to_owned()
}

/// Result payload for `OP_RUN_WORKBOOK_MACRO`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct RunMacroResult {
    pub value_text: String,
    pub immediate_output: Vec<String>,
    pub mutations: Vec<HostMutation>,
    pub auto_macros_run: Vec<String>,
    #[serde(default)]
    pub final_snapshot: Option<WorkbookSnapshot>,
    #[serde(default)]
    pub external_adodb_blocked: Option<String>,
}
