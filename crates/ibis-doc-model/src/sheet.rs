// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Worksheets: a grid of cells with values already formatted for display.
//!
//! A worksheet is read into one [`Sheet`] shape covering the used cells;
//! its charts and pictures are ordinary shapes on the same slide.

use std::sync::Arc;

pub use ibis_calc::{CellError, CellValue};

use crate::drawing::{Color, Fill, GradientPath, GradientStop, Rgb};
use crate::flow::VerticalPosition;
use crate::geometry::Emu;
use crate::model::SlideId;

/// Horizontal alignment of a cell's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellAlign {
    /// Numbers to the right, text to the left, booleans and errors centred.
    #[default]
    General,
    Left,
    Center,
    Right,
    Fill,
    Justify,
    /// Centred across the empty cells to its right that share the style.
    CenterAcross,
    /// Spread over the cell's width, the characters evenly apart
    /// (`distributed`, Japanese 均等割り付け).
    Distributed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellVerticalAlign {
    Top,
    Center,
    #[default]
    Bottom,
    Justify,
    Distributed,
}

/// How a border line is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum BorderLine {
    #[default]
    Thin,
    Hair,
    Medium,
    Thick,
    Double,
    Dotted,
    Dashed,
    DashDot,
    DashDotDot,
    MediumDashed,
    MediumDashDot,
    MediumDashDotDot,
    SlantDashDot,
}

impl BorderLine {
    /// All thirteen non-empty SpreadsheetML border styles.
    pub const ALL: [Self; 13] = [Self::Thin, Self::Hair, Self::Medium, Self::Thick, Self::Double,
        Self::Dotted, Self::Dashed, Self::DashDot, Self::DashDotDot, Self::MediumDashed,
        Self::MediumDashDot, Self::MediumDashDotDot, Self::SlantDashDot];

    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Thin => "thin", Self::Hair => "hair", Self::Medium => "medium", Self::Thick => "thick",
            Self::Double => "double", Self::Dotted => "dotted", Self::Dashed => "dashed",
            Self::DashDot => "dashDot", Self::DashDotDot => "dashDotDot", Self::MediumDashed => "mediumDashed",
            Self::MediumDashDot => "mediumDashDot", Self::MediumDashDotDot => "mediumDashDotDot", Self::SlantDashDot => "slantDashDot",
        }
    }

    pub fn from_ooxml(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.ooxml() == value)
    }

    /// The line's width in pixels at 100 %.
    pub fn width(self) -> f32 {
        match self {
            BorderLine::Hair => 0.5,
            BorderLine::Thin | BorderLine::Dotted | BorderLine::Dashed | BorderLine::DashDot | BorderLine::DashDotDot => 1.0,
            BorderLine::Medium | BorderLine::MediumDashed | BorderLine::MediumDashDot | BorderLine::MediumDashDotDot | BorderLine::SlantDashDot => 2.0,
            BorderLine::Thick | BorderLine::Double => 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Border {
    pub line: BorderLine,
    pub color: Rgb,
}

/// SpreadsheetML font underline variants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CellUnderline {
    #[default]
    None,
    Single,
    Double,
    SingleAccounting,
    DoubleAccounting,
}
impl CellUnderline {
    pub const ALL: [Self; 5] = [Self::None, Self::Single, Self::Double, Self::SingleAccounting, Self::DoubleAccounting];
    pub fn enabled(self) -> bool { self != Self::None }
    pub fn ooxml(self) -> &'static str {
        match self { Self::None => "none", Self::Single => "single", Self::Double => "double", Self::SingleAccounting => "singleAccounting", Self::DoubleAccounting => "doubleAccounting" }
    }
    pub fn from_ooxml(value: &str) -> Self {
        match value { "none" => Self::None, "double" => Self::Double, "singleAccounting" => Self::SingleAccounting, "doubleAccounting" => Self::DoubleAccounting, _ => Self::Single }
    }
}

/// The base direction of a cell's text (`alignment/@readingOrder`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ReadingOrder {
    /// By the text's first character.
    #[default]
    Context,
    LeftToRight,
    RightToLeft,
}

impl ReadingOrder {
    /// By the number the file formats give it (`ST_ReadingOrder` of xlsx, `iReadOrder` of xls and xlsb).
    pub fn from_number(number: i64) -> Self {
        match number {
            1 => Self::LeftToRight,
            2 => Self::RightToLeft,
            _ => Self::Context,
        }
    }

    pub fn number(self) -> u8 {
        self as u8
    }
}

/// The format of a cell.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellStyle {
    /// Typeface; `None` is the workbook's default.
    pub font: Option<String>,
    /// Hundredths of a point.
    pub font_size: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: CellUnderline,
    pub strike: bool,
    pub color: Rgb,
    /// The theme colour `color` is (`theme` and `tint` of the font's colour):
    /// saved as such, and `color` is that colour of the theme.
    pub color_theme: Option<ThemeColor>,
    pub fill: Option<Rgb>,
    /// The theme colour a solid `fill` is.
    pub fill_theme: Option<ThemeColor>,
    /// A gradient fill (`gradientFill`).
    pub gradient: Option<CellGradient>,
    pub left: Option<Border>,
    pub right: Option<Border>,
    pub top: Option<Border>,
    pub bottom: Option<Border>,
    /// Diagonal lines: bottom-left to top-right, and top-left to bottom-right.
    pub diagonal_up: Option<Border>,
    pub diagonal_down: Option<Border>,
    pub align: CellAlign,
    pub vertical: CellVerticalAlign,
    /// Whether the cell's alignment names its vertical position (Excel sets
    /// the lines of an explicitly bottom-aligned cell on other measures than
    /// those of a cell left at the default).
    pub vertical_set: bool,
    pub wrap: bool,
    /// Indent level (each about three characters wide).
    pub indent: u32,
    /// Shrink the text to fit the cell's width.
    pub shrink: bool,
    pub reading_order: ReadingOrder,
    /// Text rotation: 0–180 degrees, or 255 for vertical text.
    pub rotation: u8,
    /// The number format code (`General`, `#,##0`, `yyyy/m/d`).
    pub number_format: String,
    /// The workbook's cell format (`cellXfs/xf`, by index) this style was
    /// read from, or made from by changing some of it. Saving writes a
    /// style that is still that format as it, and one changed from it as a
    /// new format based on it (keeping what the model does not hold, such
    /// as theme colours and protection).
    pub xf: Option<u32>,
    /// Superscript, subscript, or normal baseline.
    pub vert_align: VerticalPosition,
    /// A two-colour pattern fill (`patternFill`): preset name, fgColor, bgColor.
    pub pattern: Option<(String, Rgb, Rgb)>,
    /// Not locked (`protection/@locked="0"`): can be changed while the
    /// sheet is protected (cells are locked by default).
    pub unlocked: bool,
    /// The formula hidden while the sheet is protected (`protection/@hidden`).
    pub formula_hidden: bool,
    /// A check box in the cell (Excel's Insert > Check Box: the format's `xfComplement` names a `Checkbox` feature
    /// property bag). A cell with it and a logical value shows a check box, ticked for TRUE, in place of the text.
    pub checkbox: bool,
}

impl Default for CellStyle {
    /// Excel's default: 11 pt, black, general alignment at the bottom.
    fn default() -> Self {
        Self {
            font: None,
            font_size: 1100,
            bold: false,
            italic: false,
            underline: CellUnderline::None,
            strike: false,
            color: Rgb::BLACK,
            color_theme: None,
            fill: None,
            fill_theme: None,
            gradient: None,
            left: None,
            right: None,
            top: None,
            bottom: None,
            diagonal_up: None,
            diagonal_down: None,
            align: CellAlign::General,
            vertical: CellVerticalAlign::Bottom,
            vertical_set: false,
            wrap: false,
            indent: 0,
            shrink: false,
            reading_order: ReadingOrder::Context,
            rotation: 0,
            number_format: "General".into(),
            xf: None,
            vert_align: VerticalPosition::Baseline,
            pattern: None,
            unlocked: false,
            formula_hidden: false,
            checkbox: false,
        }
    }
}

impl CellStyle {
    /// Whether a line of this style sits at the bottom of its cell, unturned: Excel sets such lines of a row on one baseline when it fits the row
    /// (`ibis_formats::font_digit::screen_row_parts`, GitHub issue #189).
    pub fn on_the_baseline(&self) -> bool {
        self.vertical == CellVerticalAlign::Bottom && self.rotation == 0
    }

    /// The style a sheet printed in black and white (`pageSetup/@blackAndWhite`) prints a cell in: no fill, black text, black lines
    /// (Excel for Mac's PDF of XPAGE-42: the header's blue fill gone, the grey borders black; Excel 365's PDF of GitHub issue #372's book:
    /// the text's own colour, a number format's `[Red]` and a conditional format's colour all black).
    pub fn black_and_white(&self) -> CellStyle {
        let mut style = self.clone();
        style.fill = None;
        style.fill_theme = None;
        style.gradient = None;
        style.pattern = None;
        style.color = Rgb::BLACK;
        style.color_theme = None;
        for border in [&mut style.left, &mut style.right, &mut style.top, &mut style.bottom, &mut style.diagonal_up, &mut style.diagonal_down].into_iter().flatten() {
            border.color = Rgb::BLACK;
        }
        style
    }

    /// Update effective fill and font colors according to theme color references.
    pub fn retheme(&mut self, colors: &[(String, Rgb)]) {
        if let Some(ft) = self.fill_theme {
            if let Some(rgb) = ft.resolve(colors) {
                self.fill = Some(rgb);
            }
        }
        if let Some(ct) = self.color_theme {
            if let Some(rgb) = ct.resolve(colors) {
                self.color = rgb;
            }
        }
    }
}

/// What a cell holds, as far as display goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CellKind {
    #[default]
    Empty,
    Text,
    Number,
    Boolean,
    Error,
}

impl CellKind {
    /// How a value displays.
    pub fn of(value: &CellValue) -> Self {
        match value {
            CellValue::Empty => Self::Empty,
            CellValue::Number(_) => Self::Number,
            CellValue::Text(_) => Self::Text,
            CellValue::Bool(_) => Self::Boolean,
            CellValue::Error(_) => Self::Error,
        }
    }
}

/// A colour of the workbook's theme: its place in SpreadsheetML's order
/// (0 lt1, 1 dk1, 2 lt2, 3 dk2, 4–9 accent1–6, 10 hlink, 11 folHlink) and the tint (Excel's
/// lighter/darker, in millionths: 800000 is 80 % lighter, −250000 25 %
/// darker).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ThemeColor {
    pub index: u8,
    pub tint: i32,
}

impl ThemeColor {
    pub const NAMES: [&'static str; 12] = ["lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5", "accent6", "hlink", "folHlink"];

    pub fn resolve(&self, colors: &[(String, Rgb)]) -> Option<Rgb> {
        let name = Self::NAMES.get(self.index as usize)?;
        // A theme without the hyperlink colours takes Office's own.
        let base = colors.iter().find(|(n, _)| n == name).map(|(_, c)| *c).or(match self.index {
            10 => Some(Rgb(0x0563C1)),
            11 => Some(Rgb(0x954F72)),
            _ => None,
        })?;
        Some(base.tinted(self.tint))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetCell {
    pub row: u32,
    pub column: u32,
    /// The value: typed in, or calculated by the formula (as Excel last
    /// calculated it, until it is calculated again).
    pub value: CellValue,
    /// The value as displayed (number formats applied).
    pub text: String,
    pub kind: CellKind,
    /// The formula, without the leading `=` (shared formulas already moved
    /// to this cell).
    pub formula: Option<String>,
    /// Index into [`Sheet::styles`].
    pub style: u32,
    /// The reading of the text (`rPh`, the cell's furigana), which sorting
    /// goes by in place of the characters.
    pub phonetic: Option<std::sync::Arc<str>>,
    /// The text's parts in their own fonts (rich text: `<r>` runs of the
    /// string); their texts together are the value's.
    pub runs: Option<std::sync::Arc<Vec<CellRun>>>,
}

/// A part of a cell's text in its own font. A property left `None` is the
/// cell's.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellRun {
    pub text: String,
    pub font: Option<String>,
    /// Hundredths of a point.
    pub size: Option<u32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<CellUnderline>,
    pub strike: Option<bool>,
    pub color: Option<Rgb>,
}

/// Compatibility versions currently selectable for workbook calculation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CalculationCompatibilityVersion {
    V1,
    V2,
}

impl CalculationCompatibilityVersion {
    pub const ALL: [Self; 2] = [Self::V1, Self::V2];

    pub const fn number(self) -> u32 {
        match self { Self::V1 => 1, Self::V2 => 2 }
    }
}

/// The workbook calculation mode (ECMA-376 Part 1 §18.2.3 calcPr/@calcMode).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum CalcMode {
    /// Calculations are performed whenever cell values change (default).
    #[default]
    Auto,
    /// Calculations are performed automatically, except data tables.
    AutoNoTable,
    /// Calculations are performed only when explicitly requested (e.g. F9).
    Manual,
}

impl CalcMode {
    pub const ALL: [Self; 3] = [Self::Auto, Self::AutoNoTable, Self::Manual];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::AutoNoTable => "autoNoTable",
            Self::Manual => "manual",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "auto" => Some(Self::Auto),
            "autoNoTable" => Some(Self::AutoNoTable),
            "manual" => Some(Self::Manual),
            _ => None,
        }
    }
}

/// A floating-point number compared by bits, allowing `Eq` derivations.
#[derive(Clone, Copy, Debug, Default)]
pub struct SheetFloat(pub f64);

impl PartialEq for SheetFloat {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for SheetFloat {}

impl From<f64> for SheetFloat {
    fn from(f: f64) -> Self {
        Self(f)
    }
}

impl From<SheetFloat> for f64 {
    fn from(f: SheetFloat) -> Self {
        f.0
    }
}

/// Precomputed formula dependency index for recalculation, shared across snapshots.
#[derive(Clone, Default)]
pub struct CalcIndex(pub std::sync::Arc<std::sync::Mutex<Option<ibis_calc::recalc::DependencyIndex>>>, pub std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Option<std::sync::Arc<ibis_calc::formula::Expr>>>>>);

impl std::fmt::Debug for CalcIndex {
    /// As derived; while the undo history counts a step (`command::step_bytes`) it writes only a mark and counts nothing: the index is a cache the
    /// document and every copy of the workbook share, not something a step keeps (written out, it was 21 ms of every edit of `paste_scenarios`, 12-07).
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if crate::command::add_counted_bytes(|| 0) {
            return f.write_str("CalcIndex([shared])");
        }
        f.debug_tuple("CalcIndex").field(&self.0).field(&self.1).finish()
    }
}

impl CalcIndex {
    /// Invalidate the cached dependency index. The formulas it had parsed
    /// are kept for the next one (a row inserted changes few of the formulas'
    /// texts: parsing them all again took seconds in a big workbook).
    pub fn invalidate(&self) {
        if let Ok(mut guard) = self.0.lock() {
            if let Some(mut old) = guard.take()
                && let Ok(mut kept) = self.1.lock()
            {
                *kept = old.take_cache();
            }
        }
    }

    /// Build the index for `book` from its formula cells, with the formulas parsed before.
    pub fn build(&self, book: &dyn ibis_calc::eval::Book, formulas: &[(usize, u32, u32)]) -> ibis_calc::recalc::DependencyIndex {
        let previous = self.1.lock().map(|mut k| std::mem::take(&mut *k)).unwrap_or_default();
        ibis_calc::recalc::DependencyIndex::build_with_cache(book, formulas, previous)
    }
}

impl PartialEq for CalcIndex {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for CalcIndex {}

/// A workbook's own things, beside its worksheets (which are the slides):
/// every sheet in order, including hidden ones and chart sheets, and the
/// defined names. Formulas refer to sheets by these names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workbook {
    pub sheets: Vec<WorkbookSheet>,
    pub names: Vec<DefinedName>,
    /// Dates count from 1904-01-01 (`workbookPr/@date1904`) instead of 1900.
    pub date1904: bool,
    /// Explicit workbook calculation compatibility version; absent means legacy 1.
    /// Unknown future values are retained, not rewritten to a known version.
    pub compatibility_version: Option<u32>,
    /// The format of a cell with none of its own (`cellXfs` 0), which new
    /// cells get.
    pub default_style: Option<CellStyle>,
    /// Structural changes made since the workbook was read (rows and
    /// columns inserted and deleted), in order: saving makes them in the
    /// file (`sheet_ops.rs`).
    pub structure: Vec<crate::sheet_ops::StructureEdit>,
    /// The theme's colours by name (`dk1`, `accent1`, …), for formats made
    /// in the app from the theme (a new table's style).
    pub theme_colors: Vec<(String, crate::drawing::Rgb)>,
    /// The theme's fonts (`majorFont` and `minorFont`).
    pub theme_fonts: Option<crate::text::ThemeFonts>,
    /// User-defined custom cell styles (`<cellStyles>` and `<cellStyleXfs>`).
    pub custom_cell_styles: Vec<CustomCellStyle>,
    /// Calculation mode (`calcPr/@calcMode`): auto (default), autoNoTable, or manual.
    pub calc_mode: CalcMode,
    /// Recalculate before saving (`calcPr/@calcOnSave`, default true).
    pub calc_on_save: bool,
    /// Calculation precision (`calcPr/@fullPrecision`, default true).
    /// If false, calculations and entries use displayed precision.
    pub full_precision: bool,
    /// Iterative calculation enabled (`calcPr/@iterate`, default false).
    pub iterate: bool,
    /// Maximum iterations for cyclic formulas (`calcPr/@maxIterations`, default 100).
    pub max_iterations: u32,
    /// Maximum change between iterations (`calcPr/@maxChange`, default 0.001).
    pub max_change: SheetFloat,
    /// Workbook protection (`<workbookProtection>`).
    pub protection: Option<WorkbookProtection>,
    /// Document properties (`docProps/core.xml`, `docProps/app.xml`).
    pub properties: crate::flow::DocProperties,
    /// Cached dependency index for recalculation.
    pub calc_index: CalcIndex,
    /// ユーザー設定のビュー (`<customWorkbookViews>`).
    pub custom_views: Vec<CustomWorkbookView>,
    /// ウィンドウの非表示状態 (`<bookViews><workbookView visibility="hidden"/>`).
    pub window_hidden: bool,
    /// The sheet shown when the file was left (`bookViews/workbookView/@activeTab`): its index in [`Workbook::sheets`], hidden
    /// sheets counted. The editor opens at it and hands the present sheet back when it saves.
    pub active_tab: usize,
    /// The sheets selected together (a group, `sheetView/@tabSelected` on more than one sheet): their indexes in [`Workbook::sheets`]. Empty
    /// when the file is left with the one sheet. The editor hands the group back when it saves.
    pub selected_tabs: Vec<usize>,
    /// The external workbooks the formulas refer to (`externalReferences`),
    /// in order: `[1]` in a file's formula is the first.
    pub external_books: Vec<ExternalBook>,
    /// The queries of the クエリ エディター (`xl/ibisQueries.txt`) and the parameters they use.
    pub queries: Vec<crate::query::Query>,
    pub query_parameters: Vec<crate::query::Parameter>,
}

/// An external workbook (`externalLink/externalBook`): its file's name as
/// Excel shows it in a formula (`[売上.xlsx]Sheet1!A1`), and the cells of
/// its sheets the file caches (`sheetDataSet`), which the formulas read
/// when the workbook is not open. A link that is not a workbook (DDE, OLE)
/// has no name and no sheets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalBook {
    pub name: String,
    /// Where the file is, as the link names it (`externalLinkPath`: a path
    /// or `file:///…`), for updating the cached cells from it.
    pub path: String,
    pub sheets: Vec<ExternalSheet>,
    /// The link was broken (リンクの解除): no formula refers to it, and
    /// saving takes it out of the file.
    pub broken: bool,
}

/// A sheet of an external workbook, with its cached cells by (row, column).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExternalSheet {
    pub name: String,
    pub cells: std::collections::BTreeMap<(u32, u32), CellValue>,
}

impl Workbook {
    /// Whether any hidden sheet stored in the workbook contains an Excel table (`<table>`).
    pub fn has_tables(&self) -> bool {
        self.sheets.iter().any(|ws| ws.hidden.as_ref().map_or(false, |s| !s.tables.is_empty()))
    }
}

impl Default for Workbook {
    fn default() -> Self {
        Self {
            sheets: Vec::new(),
            names: Vec::new(),
            date1904: false,
            compatibility_version: None,
            default_style: None,
            structure: Vec::new(),
            theme_colors: Vec::new(),
            theme_fonts: None,
            custom_cell_styles: Vec::new(),
            calc_mode: CalcMode::Auto,
            calc_on_save: true,
            full_precision: true,
            iterate: false,
            max_iterations: 100,
            max_change: SheetFloat(0.001),
            protection: None,
            properties: crate::flow::DocProperties::default(),
            calc_index: CalcIndex::default(),
            custom_views: Vec::new(),
            window_hidden: false,
            active_tab: 0,
            selected_tabs: Vec::new(),
            external_books: Vec::new(),
            queries: Vec::new(),
            query_parameters: Vec::new(),
        }
    }
}

/// A user-defined cell style (`<cellStyles>` and `<cellStyleXfs>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomCellStyle {
    pub name: String,
    pub format: CellStyle,
    pub include_number_format: bool,
    pub include_alignment: bool,
    pub include_font: bool,
    pub include_border: bool,
    pub include_fill: bool,
    pub include_protection: bool,
}

impl CustomCellStyle {
    /// Convert the custom cell style's active components into a list of style changes.
    pub fn to_style_changes(&self) -> Vec<crate::sheet_command::StyleChange> {
        use crate::sheet_command::{Edge, StyleChange};
        let mut changes = Vec::new();
        if self.include_number_format {
            changes.push(StyleChange::NumberFormat(self.format.number_format.clone()));
        }
        if self.include_alignment {
            changes.push(StyleChange::HorizontalAlignment(self.format.align));
            changes.push(StyleChange::VerticalAlignment(self.format.vertical));
            changes.push(StyleChange::WrapText(self.format.wrap));
            changes.push(StyleChange::IndentLevel(self.format.indent));
            changes.push(StyleChange::ShrinkToFit(self.format.shrink));
            changes.push(StyleChange::Rotation(self.format.rotation));
        }
        if self.include_font {
            changes.push(StyleChange::Font(self.format.font.clone()));
            changes.push(StyleChange::FontSize(self.format.font_size));
            changes.push(StyleChange::Bold(self.format.bold));
            changes.push(StyleChange::Italic(self.format.italic));
            changes.push(StyleChange::UnderlineKind(self.format.underline));
            changes.push(StyleChange::Strikethrough(self.format.strike));
            changes.push(StyleChange::Color(self.format.color));
            if let Some(theme) = self.format.color_theme {
                changes.push(StyleChange::ColorTheme(self.format.color, theme));
            }
        }
        if self.include_border {
            changes.push(StyleChange::Border(Edge::Left, self.format.left));
            changes.push(StyleChange::Border(Edge::Right, self.format.right));
            changes.push(StyleChange::Border(Edge::Top, self.format.top));
            changes.push(StyleChange::Border(Edge::Bottom, self.format.bottom));
        }
        if self.include_fill {
            changes.push(StyleChange::Fill(self.format.fill));
            if let Some(theme) = self.format.fill_theme {
                if let Some(c) = self.format.fill {
                    changes.push(StyleChange::FillTheme(c, theme));
                }
            }
            if let Some(p) = self.format.pattern.clone() {
                changes.push(StyleChange::Pattern(Some(p)));
            }
            if let Some(g) = self.format.gradient.clone() {
                changes.push(StyleChange::Gradient(Some(g)));
            }
        }
        if self.include_protection {
            changes.push(StyleChange::Locked(!self.format.unlocked));
            changes.push(StyleChange::FormulaHidden(self.format.formula_hidden));
        }
        changes
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetState {
    #[default]
    Visible,
    Hidden,
    VeryHidden,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkbookSheet {
    pub name: String,
    pub state: SheetState,
    /// The slide a shown worksheet is on.
    pub slide: Option<SlideId>,
    /// The cells of a hidden worksheet (for formulas that refer to it).
    pub hidden: Option<Arc<Sheet>>,
    /// The other shapes of a hidden worksheet's page (drawings, charts, pictures, controls…), kept while it is hidden and put back when it is shown (K0320).
    pub hidden_shapes: Vec<crate::model::Shape>,
    /// Not a worksheet (a chart sheet, a dialog or macro sheet).
    pub other: bool,
}

/// A defined name (`definedName`): a name for a range, a constant or a formula.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinedName {
    pub name: String,
    /// The sheet (index in [`Workbook::sheets`]) it belongs to, if it is local.
    pub sheet: Option<usize>,
    /// What it stands for, without `=`.
    pub formula: String,
    pub hidden: bool,
}

impl Workbook {
    /// The index of the sheet named `name` (case-insensitive, as Excel).
    pub fn sheet_index(&self, name: &str) -> Option<usize> {
        self.sheets.iter().position(|s| s.name.to_lowercase() == name.to_lowercase())
    }
}

/// A cell reference such as `B12` for a 0-based column and row.
pub fn cell_name(column: u32, row: u32) -> String {
    let mut letters = String::new();
    let mut c = column + 1;
    while c > 0 {
        let rem = (c - 1) % 26;
        letters.insert(0, (b'A' + rem as u8) as char);
        c = (c - 1) / 26;
    }
    format!("{letters}{}", row + 1)
}

/// A merged range, inclusive, 0-based.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellRange {
    pub first_row: u32,
    pub first_column: u32,
    pub last_row: u32,
    pub last_column: u32,
}

fn next_sheet_content_id() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A sheet's cells, shared between copies of the sheet until one of them changes a cell: a copy of a sheet (the one the screen's layout holds, the one undo keeps) costs nothing while its cells are the same, and changing a column's width does not copy a million rows. Reads as a `Vec`; changing it copies the cells first if another copy holds them.
#[derive(Clone)]
pub struct Cells(std::sync::Arc<Vec<SheetCell>>, usize);

impl std::fmt::Debug for Cells {
    /// As derived; while the undo history counts a step (`command::step_bytes`), the cells count themselves (`history_bytes`) and write only a mark.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if crate::command::add_counted_bytes(|| self.history_bytes()) {
            return f.write_str("Cells([counted])");
        }
        f.debug_tuple("Cells").field(&self.0).field(&self.1).finish()
    }
}

impl Default for Cells {
    fn default() -> Self {
        Self(std::sync::Arc::default(), next_sheet_content_id())
    }
}

impl PartialEq for Cells {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for Cells {}

impl std::ops::Deref for Cells {
    type Target = Vec<SheetCell>;
    fn deref(&self) -> &Vec<SheetCell> {
        &self.0
    }
}

impl std::ops::DerefMut for Cells {
    fn deref_mut(&mut self) -> &mut Vec<SheetCell> {
        self.1 = next_sheet_content_id();
        std::sync::Arc::make_mut(&mut self.0)
    }
}

impl Cells {
    /// The cells as a `Vec` (copied if another copy of the sheet holds them).
    pub fn into_vec(self) -> Vec<SheetCell> {
        std::sync::Arc::try_unwrap(self.0).unwrap_or_else(|shared| (*shared).clone())
    }

    /// Stable identifier for this sheet's cell/layout content across view-only zoom changes.
    pub fn content_id(&self) -> usize {
        self.1
    }

    /// Assign a fresh content identifier when the sheet's visual content or layout changes.
    pub fn bump_content_id(&mut self) {
        self.1 = next_sheet_content_id();
    }

    /// The bytes the undo history counts these cells as (#350): the list and each cell's own size, and the heap its texts hold. Every edit of a sheet keeps the sheet as it
    /// was (`RestoreAll`), whose cells were written out as `Debug` text on each edit, seconds per edit of a sheet of a million cells (12-07: a filter on 840 000 cells 3 to
    /// 12 s, `issue37_49`); counted so, and remembered by the content's identifier, which every change of a cell renews, so cells shared between copies of a sheet (the
    /// history's, the workbook's context of each sheet) are counted once.
    pub(crate) fn history_bytes(&self) -> usize {
        // The last counts: an edit counts the workbook's sheets as they were before it (each sheet's context holds every sheet's cells again), which the edit before it left.
        const REMEMBERED: usize = 256;
        ibis_tls::thread_local! {
            static COUNTED: std::cell::RefCell<std::collections::VecDeque<(usize, usize)>> = const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
        }
        if let Some(bytes) = COUNTED.with(|c| c.borrow().iter().find(|(id, _)| *id == self.1).map(|(_, bytes)| *bytes)) {
            return bytes;
        }
        let bytes = std::mem::size_of::<Vec<SheetCell>>() + self.0.capacity() * std::mem::size_of::<SheetCell>() + self.0.iter().map(SheetCell::heap_bytes).sum::<usize>();
        COUNTED.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() == REMEMBERED {
                c.pop_front();
            }
            c.push_back((self.1, bytes));
        });
        bytes
    }
}

impl SheetCell {
    /// The heap a cell holds beyond its own size: its texts (value, shown text, formula, reading) and its rich text's runs (`Cells::history_bytes`).
    fn heap_bytes(&self) -> usize {
        // An `Arc`'s two counts are with its value on the heap.
        const ARC: usize = 2 * std::mem::size_of::<usize>();
        let value = match &self.value {
            CellValue::Text(t) => t.capacity(),
            _ => 0,
        };
        let runs = self.runs.as_ref().map_or(0, |runs| {
            ARC + std::mem::size_of::<Vec<CellRun>>() + runs.capacity() * std::mem::size_of::<CellRun>() + runs.iter().map(|r| r.text.capacity() + r.font.as_ref().map_or(0, String::capacity)).sum::<usize>()
        });
        value + self.text.capacity() + self.formula.as_ref().map_or(0, String::capacity) + self.phonetic.as_ref().map_or(0, |p| ARC + p.len()) + runs
    }
}

impl From<Vec<SheetCell>> for Cells {
    fn from(cells: Vec<SheetCell>) -> Self {
        Cells(std::sync::Arc::new(cells), next_sheet_content_id())
    }
}

impl<'a> IntoIterator for &'a Cells {
    type Item = &'a SheetCell;
    type IntoIter = std::slice::Iter<'a, SheetCell>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &'a mut Cells {
    type Item = &'a mut SheetCell;
    type IntoIter = std::slice::IterMut<'a, SheetCell>;
    fn into_iter(self) -> Self::IntoIter {
        self.1 = next_sheet_content_id();
        std::sync::Arc::make_mut(&mut self.0).iter_mut()
    }
}

/// Workbook-level context cached on each [`Sheet`] so single-sheet consumers
/// (such as conditional formatting evaluation) can resolve defined names,
/// cross-sheet references, the sheet's own index/name, and the 1904 date system.
#[derive(Debug, Clone, Default)]
pub struct SheetBookContext {
    pub sheet_name: String,
    pub sheet_index: usize,
    pub defined_names: std::sync::Arc<[DefinedName]>,
    pub date1904: bool,
    pub sheets: std::sync::Arc<[(String, Cells)]>,
}

impl SheetBookContext {
    /// Whether two contexts carry identical workbook state and sheet cell content IDs.
    pub fn exact_eq(&self, other: &Self) -> bool {
        self.sheet_name == other.sheet_name
            && self.sheet_index == other.sheet_index
            && self.date1904 == other.date1904
            && self.defined_names == other.defined_names
            && self.sheets.len() == other.sheets.len()
            && self
                .sheets
                .iter()
                .zip(other.sheets.iter())
                .all(|((na, ca), (nb, cb))| na == nb && ca.content_id() == cb.content_id())
    }
}

impl PartialEq for SheetBookContext {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Eq for SheetBookContext {}

/// The height of a row with nothing in it, by where the sheet comes from (Microsoft Excel for Windows' COM measurement of 27 workbooks,
/// 2026-11-09, `tasks/doc/row-height-rowprobe.txt`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DefaultRowRule {
    /// The height the file has, of a sheet converted from an .xls or .ods (a ROW record's height, DEFAULTROWHEIGHT's where there is none: Excel
    /// measured no font for them).
    #[default]
    AsSaved,
    /// `customHeight` on `<sheetFormatPr>`: the default row is its `defaultRowHeight`, and so is a row with no height of its own whatever is in it
    /// (Excel fits it only when asked: `ibis-office-app`'s `xlsx::row_fit::fit_measured_rows`).
    CustomHeight,
    /// The Normal font's row (ＭＳ Ｐゴシック 11 13.5 pt, 游ゴシック 11 18.75, Calibri 11 15): `<sheetFormatPr>` is there with no
    /// `customHeight`, so its `defaultRowHeight` is ignored (a reference value of the program that saved the file).
    ByFont,
    /// No `<sheetFormatPr>`: the rows without a `<row>` are 18.75 pt (Excel's standard height on that PC), the rows with cells the fonts'.
    NoFormat,
}

/// A value the app works out when it opens a file and that is not part of the file: two sheets are equal whatever it holds
/// (reading a file again gives the sheet without it), and it is not saved. Compare its contents through `.0`.
#[derive(Clone, Debug, Default)]
pub struct Unsaved<T>(pub T);

impl<T> PartialEq for Unsaved<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Eq for Unsaved<T> {}

impl<T> std::ops::Deref for Unsaved<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> std::ops::DerefMut for Unsaved<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

/// A part of a reading (`rPh`): its text and the first character of the cell's text it stands over (`sb`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticPart {
    pub text: String,
    pub start: usize,
}

/// How the reading of one cell's string is drawn (ECMA-376 18.4.3 `rPh`, 18.4.6 `phoneticPr` of the `si`): each part from the
/// character it stands over, in the font `phoneticPr/@fontId` of the string names (a string with no `phoneticPr` has font 0 and
/// no alignment: it does not fall back to the sheet's).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneticDetail {
    pub parts: Vec<PhoneticPart>,
    /// Typeface and size (hundredths of a point) of the font; `None`: not named in the file.
    pub font: Option<String>,
    pub size: Option<u32>,
}

/// What the reader works out about the furigana of a sheet (not part of the file).
#[derive(Clone, Debug, Default)]
pub struct PhoneticInfo {
    pub cells: std::collections::HashMap<(u32, u32), std::sync::Arc<PhoneticDetail>>,
    /// The rows that take a line for furigana (a cell shows it, or `row/@ph`): the font of the line (typeface, size in hundredths
    /// of a point) and the height the reader estimated for it, in hundredths of a point.
    pub rows: std::collections::BTreeMap<u32, (Option<String>, u32, u32)>,
}

/// Where a worksheet was left, as the file keeps it in its `sheetView` (Excel writes it at each save): the cell at the top left of
/// what scrolls, and the selected cell and range. Cells are `(column, row)`, 0-based. The editor reads it when the file is opened
/// and hands the present positions back when it saves (`ibis_formats::SaveOptions` gets the sheet as it is, with these set).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetViewPosition {
    /// `sheetView/@topLeftCell`: the first cell of the (top-left) pane's view.
    pub top_left: Option<(u32, u32)>,
    /// `sheetView/pane/@topLeftCell`: the first cell of the bottom-right pane's view, when the panes are frozen or split.
    pub pane_top_left: Option<(u32, u32)>,
    /// `selection/@activeCell` (of the active pane).
    pub active_cell: Option<(u32, u32)>,
    /// `selection/@sqref` (of the active pane): the selected range (a single cell is the cell itself).
    pub selection: Option<CellRange>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    /// Column widths, in EMU (0 for a hidden column).
    pub columns: Vec<Emu>,
    /// Row heights, in EMU (0 for a hidden row).
    pub rows: Vec<Emu>,
    /// Rows whose height the file fixes (`customHeight`). `rows` keeps the stored height; printing lays
    /// these rows out on whole points (Excel truncates a fractional stored height there).
    pub custom_rows: std::collections::BTreeSet<u32>,
    /// Columns whose width the user (or the file: `customWidth="1"`) fixed. A column outside this set
    /// widens by itself when a number wider than it is entered, and its width is not saved (as in Excel).
    pub custom_columns: std::collections::BTreeSet<u32>,
    /// Columns whose current width the sheet chose by itself (a number entered that is wider than the column). Such a width is
    /// not saved, so the file opens with the column as it was (as Excel's). Every other change of a width is saved: fixed by hand,
    /// fitted to the contents, hidden or shown again.
    pub widened_columns: std::collections::BTreeSet<u32>,
    /// Cells with a value or a visible format, in row-major order.
    pub cells: Cells,
    pub styles: Vec<CellStyle>,
    pub merges: Vec<CellRange>,
    /// Whether to draw the grid lines between cells.
    pub grid_lines: bool,
    /// Whether to draw the row numbers and column letters (`showRowColHeaders`).
    pub headings: bool,
    /// The sheet runs right to left (`sheetView/@rightToLeft`): column A is at the right edge (a sheet of Hebrew or Arabic).
    pub right_to_left: bool,
    /// The range printed (`_xlnm.Print_Area`), if one is set.
    pub print_area: Option<CellRange>,
    /// The colour of the sheet's tab (`sheetPr/tabColor`).
    pub tab_color: Option<Rgb>,
    /// The totals of the row groups are above their details (`sheetPr/outlinePr/@summaryBelow="0"`; Excel's データ > アウトライン の設定:
    /// 詳細データの下 unchecked), so the − / + button of a group is in the row before it.
    pub outline_summary_above: bool,
    /// The totals of the column groups are at the left of their details (`outlinePr/@summaryRight="0"`).
    pub outline_summary_left: bool,
    /// Frozen panes: the columns and rows (counts from the top left) that
    /// stay in view while the rest scrolls.
    pub frozen: Option<(u32, u32)>,
    /// Split panes: the columns and rows (counts from the top left) where
    /// the window is split into scrollable panes (`pane/@state="split"`).
    pub split: Option<(u32, u32)>,
    /// シートの保護 (`sheetProtection`), when the sheet is protected.
    pub protection: Option<SheetProtection>,
    /// 範囲の編集の許可 (`protectedRanges`), allowing specific ranges to be
    /// edited even when the sheet is protected.
    pub protected_ranges: Vec<ProtectedRange>,
    /// Shown in page break preview (`sheetView/@view`), where the area
    /// outside the print area is greyed.
    pub page_break_preview: bool,
    /// Shown in page layout view (`sheetView/@view="pageLayout"`): the
    /// pages' paper, margins and numbers drawn over the cells.
    pub page_layout: bool,
    /// Whether to show the ruler in page layout view (`sheetView/@showRuler`).
    pub show_ruler: bool,
    /// The zoom the sheet is shown at in percent (`sheetView/@zoomScale`),
    /// if not 100%.
    pub zoom: Option<u16>,
    /// How the sheet is printed.
    pub print: SheetPrint,
    /// The height of a row and the width of a column with no size of
    /// their own (for rows and columns inserted).
    pub default_row: Emu,
    pub default_column: Emu,
    /// The rows (0-based) that have no height of their own (`customHeight`) and no wrapping text: Excel measures them by the
    /// fonts in them, whatever height the file stored (`ibis-office-app`'s `xlsx::row_fit` does, where the fonts can be read).
    /// Not saved; empty for a sheet made here.
    pub measured_rows: Unsaved<Vec<u32>>,
    /// The height each of the `measured_rows` was given when the sheet was opened (what the fonts in it measure, which is not
    /// what the file stored). A row still at that height is not a height the person chose: saving does not write it.
    pub fitted_rows: Unsaved<std::collections::BTreeMap<u32, Emu>>,
    /// The inner id of each row and of each column (by position), which goes with the row or column when rows or columns are inserted or deleted before it: something
    /// that points at a cell (a finding of the machine readability check) keeps its row and column ids and finds the cell again wherever it went (`line_id`, `line_index`).
    /// Empty until the first insert or delete (then the id of the row at `i` is `i + 1`). Not saved.
    pub row_ids: Unsaved<Vec<u32>>,
    pub column_ids: Unsaved<Vec<u32>>,
    /// How the rows with nothing in them (and the sheet's default row) are as high as: see [`DefaultRowRule`]. Not saved.
    pub default_row_rule: Unsaved<DefaultRowRule>,
    /// A sheet converted from an .xls: the rows with a ROW record stay at the height saved when the file opens (Excel lays them out so),
    /// the app does not measure them by their text either. Not saved.
    pub rows_as_saved: Unsaved<bool>,
    /// How many rows the file prints (0: all of `rows`). Rows past it hold only a height (`<row ht customHeight/>` with no cell):
    /// Excel keeps them but prints no page for them, so printing lays the sheet out without them. Not saved.
    pub printed_rows: Unsaved<u32>,
    /// The heights the file declares for its custom-height rows (`row/@ht`), before they are cut to whole screen pixels in `rows`: Excel for Windows prints them as they are declared (GitHub issue #189:
    /// a row of 20 pt prints 18.48 pt where the 19.5 pt of 26 screen pixels would print 17.99), 0 for a row that has none. Not saved.
    pub declared_rows: Unsaved<Vec<Emu>>,
    /// The declared `defaultRowHeight` before Windows screen-pixel flooring (`CustomHeight` / `AsSaved`), for printing and sheet duplication (`export.rs`, `save/xlsx_structure.rs`, K0231).
    pub declared_default_row: Unsaved<Emu>,
    /// The sheet is laid out as Excel for Windows prints it (a PDF): its text in the printer's units. Not saved.
    pub printed: Unsaved<bool>,
    /// The width the file gives each column of a `<col width>` of its own, in characters (the `columns` are its pixels on the
    /// screen): Excel for Windows breaks a printed cell's text in a column of ECMA-376's width with the printer's digit. Not saved.
    pub column_chars: Unsaved<std::collections::BTreeMap<u32, f64>>,
    /// Printed (`printed`), how much wider than `columns` each column's text may be (EMU; see `column_chars`). Not saved.
    pub printed_text_extra: Unsaved<Vec<Emu>>,
    /// Printed (`printed`), whether the text is laid out with its font's pair kerning (游ゴシック's: `ibis_office_render::font_metrics::yugothic_kern_em`): Excel for Windows does where no printed cell that is not wrapped
    /// holds a character past Latin-1 (GitHub issue #305). Not saved.
    pub printed_kerned: Unsaved<bool>,
    /// The font sizes the styles had (hundredths of a point) before the printed layout rounded them to the printer's pixels (`printed`): Excel rounds a font at the scale it prints at,
    /// so a text printed at another scale than 100 % is sized from these (K0145, #325: a stacked text's em and pitch). Parallel to `styles`; empty where the sheet is not printed.
    pub printed_font_sizes: Unsaved<Vec<u32>>,
    /// The rows that were as high as a row can be (`sheet_limits::MAX_ROW_HEIGHT_PT`) before the printed layout made `rows` the printer's (`printed`): a text fitted to one of them may be
    /// longer than it (`row_at_limit`). Not saved.
    pub printed_rows_at_limit: Unsaved<std::collections::BTreeSet<u32>>,
    /// Printed (`printed`) on Excel for Windows, the workbook's Normal font's `S` (`print_scale_s`, GitHub issue #364): how many printer pixels a screen pixel under the last baseline of a
    /// cell aligned to the bottom is. `None` for a Normal font not measured (the `ceil(600 / 96)` of before). Not saved.
    pub printed_scale_s: Unsaved<Option<f64>>,
    /// The font of each `<col>` of the file (first column, last column, typeface, size in hundredths of a point; `None` and 0 when
    /// the column has no style of its own, so it is the Normal font): a cell no one wrote takes its column's style, and Excel
    /// measures a row by all the cells of it, the unwritten ones too. Not saved.
    pub column_fonts: Unsaved<Vec<(u32, u32, Option<String>, u32)>>,
    /// The style (an index into `styles`) of each `<col style>` of the file that shows something on its own (a border, a fill or a pattern): the first column, the last column and the style.
    /// A cell no one wrote shows it, on the screen and in print (the part of it the text of a cell reaches), without being a cell of the sheet: the used range does not change. The
    /// file keeps its `<col style>` when it is saved (the saver edits the file's own XML). Not saved.
    pub column_styles: Unsaved<Vec<(u32, u32, u32)>>,
    /// The font of the style of each row that has one of its own (`<row s customFormat="1">`; `None` and 0 for the Normal style):
    /// the cells of the row no one wrote take it, not their column's; and whether that style is at the bottom (`CellStyle::on_the_baseline`). Not saved.
    pub row_fonts: Unsaved<std::collections::BTreeMap<u32, (Option<String>, u32, bool)>>,
    /// The fonts (typeface, size in hundredths of a point) of the cells written in each row of the file, empty ones too, and the ones in
    /// merged ranges of one row, but not the ones in ranges over several rows, each with whether its style is at the bottom (`CellStyle::on_the_baseline`). Excel measures
    /// a row by them and by the cells no one wrote. Not saved.
    pub written_fonts: Unsaved<std::collections::BTreeMap<u32, Vec<(Option<String>, u32, bool)>>>,
    /// Whether the cells no one wrote (the file's first cell format, `cellXfs[0]`, in the Normal font) are at the bottom (`CellStyle::on_the_baseline`): their line then stands on
    /// the baseline of the row's bottom-aligned cells when Excel fits the row (GitHub issue #189). True where there is no file (a cell's default is the bottom). Not saved.
    pub unwritten_on_the_baseline: Unsaved<bool>,
    /// The format of the cells no one wrote (`cellXfs[0]`) where they are at the bottom (`unwritten_on_the_baseline`) and the file names the Normal cell style
    /// (`<cellStyle builtinId="0">`): printed, they then stand on the row's last baseline (K0177: Excel 365's PDFs of two workbooks alike but for the `cellStyles`, `room0.xlsx`
    /// without and `room1.xlsx` with: only room1's 9 pt cells stand 26 printer pixels up, on the Normal font's). `None` where there is no file. Not saved.
    pub unwritten_on_the_printed_baseline: Unsaved<Option<CellStyle>>,
    /// The Normal font's size (hundredths of a point) and its row on the screen (Excel for Windows' rule, `ibis_formats::font_digit::screen_row_px`) at each em of 1, 2, 3...
    /// pixels, as far as the outline's buttons need it (`ibis_office_shell::sheet_metrics::outline_button_size`, GitHub issue #291). Set where the font can be measured
    /// (`ibis-office-xlsx`'s `row_fit`); `None` for a sheet whose font cannot be. Not saved.
    pub normal_font_rows: Unsaved<Option<(u32, std::sync::Arc<[u16]>)>>,
    /// The rows are not yet fitted to what is in them (GitHub issue #418): a workbook opens with only the sheet it shows fitted, and the others
    /// are fitted after the first frame or the moment anything shows, prints, saves or reads them (`ibis-office-xlsx`'s `row_fit::confirm_rows`,
    /// the one place that clears it). Not saved.
    pub rows_unconfirmed: Unsaved<bool>,
    /// The sheet is not read yet (GitHub issue #418): a workbook opens with the sheet it shows read, the others stand in as empty sheets of
    /// their names until they are read, after the first frame or the moment anything shows, prints, saves or reads them
    /// (`ibis_formats::BookRest`, through `ibis-office-shell`'s `BaseEditor::confirm_rows`). Not saved.
    pub unread: Unsaved<bool>,
    /// The formulas of the sheet that have no value yet wait for the sheets not read (GitHub issue #418, T15, D5): the cells show that they are
    /// being calculated, not an empty value, until the workbook is read to its end (`ibis_formats::BookRest::finish` clears it). Not saved.
    pub calc_waiting: Unsaved<bool>,
    /// The height of each hidden row and the width of each hidden column
    /// (their size in `rows` and `columns` is 0), to show them at again.
    pub hidden_rows: std::collections::BTreeMap<u32, Emu>,
    pub hidden_columns: std::collections::BTreeMap<u32, Emu>,
    /// The dynamic array formulas (Excel 365's: an array result spills
    /// into the cells beside it), by their cell (row, column), with the
    /// area their result takes (just the cell when it is one value). When
    /// the cell shows `#SPILL!`, that area was blocked and holds nothing
    /// of it; otherwise its other cells hold the result's values.
    pub spills: std::collections::BTreeMap<(u32, u32), CellRange>,
    /// Conditional formats (`conditionalFormatting`), in the file's order.
    pub conditional: Vec<ConditionalFormat>,
    /// Rules only Excel 2010 has (`x14:cfRule` in the sheet's `extLst` that no rule of 2007 names: the icon sets
    /// 3Stars, 3Triangles and 5Boxes): drawn like the others, never written back (the file keeps them as they are).
    pub conditional_x14: Vec<ConditionalFormat>,
    /// Data validation (`dataValidations`), in the file's order.
    pub validations: Vec<Validation>,
    /// Hyperlinks (`hyperlinks`), in the file's order.
    pub hyperlinks: Vec<Hyperlink>,
    /// Comments on cells (`comments`), in the file's order.
    pub comments: Vec<SheetComment>,
    /// Outline (group) levels of rows and columns (`outlineLevel`, 1–8).
    pub outline_rows: std::collections::BTreeMap<u32, u8>,
    pub outline_columns: std::collections::BTreeMap<u32, u8>,
    /// The rows (columns) whose group is collapsed (`row/@collapsed`, `col/@collapsed`): the row after the group, the one with its + button. Which
    /// rows are hidden is `rows`; this is what Excel keeps to show again only what was not collapsed on its own (an inner group stays collapsed
    /// when the outer one is shown).
    pub collapsed_rows: std::collections::BTreeSet<u32>,
    pub collapsed_columns: std::collections::BTreeSet<u32>,
    /// The filter over a table (`autoFilter`), if one is set.
    pub auto_filter: Option<AutoFilter>,
    /// Rows excluded when the filter was applied; edits do not reapply it.
    pub filtered_rows: std::collections::BTreeSet<u32>,
    /// The tables (`tableParts`) on the sheet, for their structured
    /// references (`Table1[Column]`).
    pub tables: Vec<SheetTable>,
    /// Sparklines (`x14:sparklineGroups` in the sheet's `extLst`).
    pub sparklines: Vec<SparklineGroup>,
    /// Threaded comments (Excel 365's コメント, beside the notes in
    /// `comments`), as read: shown, not yet edited.
    pub threads: Vec<ThreadedComment>,
    /// Pivot tables (ピボットテーブル) on the sheet.
    pub pivots: Vec<crate::pivot::PivotTable>,
    /// What-If data tables (`{=TABLE(…)}`): the cells they fill hold values only.
    pub data_tables: Vec<DataTable>,
    /// データ統合 (`<dataConsolidate>`).
    pub data_consolidate: Option<DataConsolidate>,
    /// What-If 分析のシナリオ (`<scenarios>`).
    pub scenarios: Option<SheetScenarios>,
    /// ユーザー設定のシート ビュー (`<customSheetViews>`).
    pub custom_views: Vec<CustomSheetView>,
    /// ふりがなを表示しているか（`phonetic_shown` が空でない、または表示に切り替えた状態）。
    pub show_phonetic: bool,
    /// ふりがなを表示するセル (行, 列)。Excel の仕組みどおり、セルの `c/@ph`、行の `row/@ph`、
    /// 列の `col/@phonetic`（ECMA-376 18.3.1.4・18.3.1.73・18.3.1.13）が立っているセルのうち、
    /// ふりがな（`rPh`）を持つもの。ここに無いセルは、ふりがなを持っていても表示しない。
    pub phonetic_shown: std::collections::HashSet<(u32, u32)>,
    /// How each reading is drawn and what it adds to its row (read from the file, not saved: see [`PhoneticInfo`]).
    pub phonetic_info: Unsaved<PhoneticInfo>,
    /// ふりがなの設定 (`<phoneticPr>`).
    pub phonetic_pr: Option<PhoneticProperties>,
    /// エラー チェックで無視するエラー (`ignoredErrors`).
    pub ignored_errors: Vec<crate::error_check::IgnoredError>,
    /// The cells that hold a picture (セル内の画像, Excel 365's 「セルに配置」,
    /// `vm` of the cell → `rdrichvalue.xml`): where it is, and which of the
    /// workbook's rich value relationships (`richValueRel.xml`) is its file.
    /// The picture is drawn as a shape over the cell.
    pub cell_images: Vec<CellImage>,
    /// The pictures IMAGE shows from an address, by cell (row, column): what the calculation of the formula asked for
    /// (the address read as any reference is, other sheets, names and other workbooks too). Not in the file.
    pub web_images: std::collections::BTreeMap<(u32, u32), ibis_calc::eval::ImageSpec>,
    /// 数式の表示 (`sheetView/@showFormulas`).
    pub show_formulas: bool,
    /// ゼロ値の表示 (`sheetView/@showZeros`, 既定 true).
    pub show_zeros: bool,
    /// インクの非表示.
    pub hide_ink: bool,
    /// Where the sheet was left (`sheetView`: top-left cell, selection).
    pub view: SheetViewPosition,
    /// Cached workbook context for single-sheet evaluation (conditional formatting, etc.).
    pub book_context: SheetBookContext,
}

impl Default for Sheet {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            cells: Cells::default(),
            styles: Vec::new(),
            merges: Vec::new(),
            grid_lines: false,
            headings: false,
            right_to_left: false,
            print_area: None,
            tab_color: None,
            outline_summary_above: false,
            outline_summary_left: false,
            frozen: None,
            split: None,
            protection: None,
            protected_ranges: Vec::new(),
            page_break_preview: false,
            page_layout: false,
            show_ruler: false,
            zoom: None,
            print: SheetPrint::default(),
            default_row: 0,
            default_column: 0,
            measured_rows: Unsaved::default(),
            fitted_rows: Unsaved::default(),
            default_row_rule: Unsaved::default(),
            rows_as_saved: Unsaved::default(),
            printed_rows: Unsaved::default(),
            declared_rows: Unsaved::default(),
            declared_default_row: Unsaved::default(),
            printed: Unsaved::default(),
            column_chars: Unsaved::default(),
            printed_text_extra: Unsaved::default(),
            printed_kerned: Default::default(),
            printed_font_sizes: Unsaved::default(),
            printed_rows_at_limit: Unsaved::default(),
            printed_scale_s: Unsaved::default(),
            row_ids: Unsaved::default(),
            column_ids: Unsaved::default(),
            column_fonts: Unsaved::default(),
            column_styles: Unsaved::default(),
            row_fonts: Unsaved::default(),
            written_fonts: Unsaved::default(),
            unwritten_on_the_baseline: Unsaved(true),
            unwritten_on_the_printed_baseline: Unsaved(None),
            normal_font_rows: Unsaved::default(),
            rows_unconfirmed: Unsaved::default(),
            unread: Unsaved::default(),
            calc_waiting: Unsaved::default(),
            hidden_rows: std::collections::BTreeMap::new(),
            custom_rows: std::collections::BTreeSet::new(),
            custom_columns: std::collections::BTreeSet::new(),
            widened_columns: std::collections::BTreeSet::new(),
            hidden_columns: std::collections::BTreeMap::new(),
            spills: std::collections::BTreeMap::new(),
            conditional: Vec::new(),
            conditional_x14: Vec::new(),
            validations: Vec::new(),
            hyperlinks: Vec::new(),
            comments: Vec::new(),
            outline_rows: std::collections::BTreeMap::new(),
            outline_columns: std::collections::BTreeMap::new(),
            collapsed_rows: std::collections::BTreeSet::new(),
            collapsed_columns: std::collections::BTreeSet::new(),
            auto_filter: None,
            filtered_rows: std::collections::BTreeSet::new(),
            tables: Vec::new(),
            sparklines: Vec::new(),
            threads: Vec::new(),
            pivots: Vec::new(),
            data_tables: Vec::new(),
            data_consolidate: None,
            scenarios: None,
            custom_views: Vec::new(),
            show_phonetic: false,
            phonetic_shown: Default::default(),
            phonetic_info: Default::default(),
            phonetic_pr: None,
            ignored_errors: Vec::new(),
            cell_images: Vec::new(),
            web_images: std::collections::BTreeMap::new(),
            show_formulas: false,
            show_zeros: true,
            hide_ink: false,
            view: SheetViewPosition::default(),
            book_context: SheetBookContext::default(),
        }
    }
}

/// A picture in a cell (see [`Sheet::cell_images`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellImage {
    pub row: u32,
    pub column: u32,
    /// The index among `richValueRel.xml`'s `rel`s.
    pub index: u32,
}

/// ふりがなの種類 (`type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhoneticType {
    HalfwidthKatakana,
    #[default]
    FullwidthKatakana,
    Hiragana,
    NoConversion,
}

impl PhoneticType {
    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::HalfwidthKatakana => "halfwidthKatakana",
            Self::FullwidthKatakana => "fullwidthKatakana",
            Self::Hiragana => "Hiragana",
            Self::NoConversion => "noConversion",
        }
    }

    pub fn from_ooxml(s: &str) -> Option<Self> {
        match s {
            "halfwidthKatakana" => Some(Self::HalfwidthKatakana),
            "fullwidthKatakana" => Some(Self::FullwidthKatakana),
            "Hiragana" | "hiragana" => Some(Self::Hiragana),
            "noConversion" => Some(Self::NoConversion),
            _ => None,
        }
    }
}

/// ふりがなの配置 (`alignment`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhoneticAlignment {
    #[default]
    Left,
    Center,
    Distributed,
    NoControl,
}

impl PhoneticAlignment {
    pub fn to_ooxml(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Center => "center",
            Self::Distributed => "distributed",
            Self::NoControl => "noControl",
        }
    }

    pub fn from_ooxml(s: &str) -> Option<Self> {
        match s {
            "left" => Some(Self::Left),
            "center" => Some(Self::Center),
            "distributed" => Some(Self::Distributed),
            "noControl" => Some(Self::NoControl),
            _ => None,
        }
    }
}

/// ふりがなのプロパティ (`<phoneticPr>`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhoneticProperties {
    pub font_id: u32,
    /// `font_id` の字の大きさ（`fonts/font/sz`。1/100 pt）。読み込みで求める（書き出しは `font_id` だけを使う）。
    pub font_size: Option<u32>,
    pub phonetic_type: PhoneticType,
    pub alignment: PhoneticAlignment,
}

/// ユーザー設定のブック ビュー (`<customWorkbookView>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomWorkbookView {
    /// ビュー名 (`name`).
    pub name: String,
    /// 一意の識別子 (`guid`).
    pub guid: String,
    /// 印刷設定を含める (`includePrintSettings`, 既定 true).
    pub include_print_settings: bool,
    /// 非表示の行・列・フィルターの設定を含める (`includeHiddenRowCol`, 既定 true).
    pub include_hidden: bool,
    /// ビュー作成時のアクティブ シート インデックス (0-based, OOXML では `activeSheetId`).
    pub active_sheet_index: usize,
}

/// ユーザー設定のシート ビュー (`<customSheetView>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomSheetView {
    /// 紐づく CustomWorkbookView の GUID.
    pub guid: String,
    /// ビュー名 (`name`).
    pub name: String,
    /// ズーム倍率 (`scale`).
    pub zoom: Option<u16>,
    /// 枠線（グリッド線）の表示 (`showGridLines`).
    pub grid_lines: bool,
    /// 行番号・列記号（見出し）の表示 (`showRowCol`).
    pub headings: bool,
    /// ルーラーの表示 (`showRuler`).
    pub show_ruler: bool,
    /// 改ページ プレビュー (`view="pageBreakPreview"`).
    pub page_break_preview: bool,
    /// ウィンドウ枠の固定 (`<pane>`).
    pub frozen: Option<(u32, u32)>,
    /// ウィンドウの分割 (`<pane state="split">`).
    pub split: Option<(u32, u32)>,
    /// アクティブ セル (`<selection activeCell="...">`).
    pub active_cell: Option<(u32, u32)>,
    /// 選択範囲 (`<selection sqref="...">`).
    pub selection_range: Option<CellRange>,
    /// 印刷設定 (`includePrintSettings` が true の場合にスナップショット保存).
    pub print: Option<SheetPrint>,
    /// 非表示の行 (`includeHidden` が true の場合にスナップショット保存: row -> height).
    pub hidden_rows: Option<std::collections::BTreeMap<u32, Emu>>,
    /// 非表示の列 (`includeHidden` が true の場合にスナップショット保存: col -> width).
    pub hidden_columns: Option<std::collections::BTreeMap<u32, Emu>>,
    /// オートフィルター (`includeHidden` が true の場合にスナップショット保存).
    pub auto_filter: Option<Option<AutoFilter>>,
    /// フィルター除外行 (`includeHidden` が true の場合にスナップショット保存).
    pub filtered_rows: Option<std::collections::BTreeSet<u32>>,
    /// 数式の表示 (`showFormulas`).
    pub show_formulas: bool,
    /// ゼロ値の表示 (`showZeros`, 既定 true).
    pub show_zeros: bool,
}

impl Default for CustomSheetView {
    fn default() -> Self {
        Self {
            guid: String::new(),
            name: String::new(),
            zoom: None,
            grid_lines: false,
            headings: false,
            show_ruler: false,
            page_break_preview: false,
            frozen: None,
            split: None,
            active_cell: None,
            selection_range: None,
            print: None,
            hidden_rows: None,
            hidden_columns: None,
            auto_filter: None,
            filtered_rows: None,
            show_formulas: false,
            show_zeros: true,
        }
    }
}

/// データ テーブル (`<f t="dataTable">`): `range` is the block of results; the
/// values it substitutes are in the row above and the column left of it,
/// and the formulas in the row above (inputs down a column), the column
/// left of it (inputs along a row) or the corner (two inputs).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataTable {
    pub range: CellRange,
    /// 行の入力セル (the values across the top go in it), (row, column).
    pub row_input: Option<(u32, u32)>,
    /// 列の入力セル (the values down the left go in it).
    pub column_input: Option<(u32, u32)>,
}

/// A consolidate function (`dataConsolidate/@function`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConsolidateFunction {
    #[default]
    Sum,
    Count,
    Average,
    Max,
    Min,
    Product,
    CountNums,
    StdDev,
    StdDevp,
    Var,
    Varp,
}

impl ConsolidateFunction {
    pub const ALL: [Self; 11] = [
        Self::Sum,
        Self::Count,
        Self::Average,
        Self::Max,
        Self::Min,
        Self::Product,
        Self::CountNums,
        Self::StdDev,
        Self::StdDevp,
        Self::Var,
        Self::Varp,
    ];

    pub fn ooxml(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Count => "count",
            Self::Average => "average",
            Self::Max => "max",
            Self::Min => "min",
            Self::Product => "product",
            Self::CountNums => "countNums",
            Self::StdDev => "stdDev",
            Self::StdDevp => "stdDevp",
            Self::Var => "var",
            Self::Varp => "varp",
        }
    }

    pub fn from_ooxml(s: &str) -> Option<Self> {
        match s {
            "sum" => Some(Self::Sum),
            "count" => Some(Self::Count),
            "average" => Some(Self::Average),
            "max" => Some(Self::Max),
            "min" => Some(Self::Min),
            "product" => Some(Self::Product),
            "countNums" => Some(Self::CountNums),
            "stdDev" => Some(Self::StdDev),
            "stdDevp" => Some(Self::StdDevp),
            "var" => Some(Self::Var),
            "varp" => Some(Self::Varp),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sum => "合計",
            Self::Count => "個数",
            Self::Average => "平均",
            Self::Max => "最大値",
            Self::Min => "最小値",
            Self::Product => "積",
            Self::CountNums => "数値の個数",
            Self::StdDev => "標本標準偏差",
            Self::StdDevp => "標準偏差",
            Self::Var => "標本分散",
            Self::Varp => "分散",
        }
    }
}

/// データ統合 (`<dataConsolidate>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DataConsolidate {
    pub function: ConsolidateFunction,
    pub left_labels: bool,
    pub top_labels: bool,
    pub link: bool,
    pub data_refs: Vec<String>,
}

/// Parameters for inserting subtotals into a sheet (`データ > 小計`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtotalParams {
    /// The entire data range including the top header row.
    pub range: CellRange,
    /// The 0-based column index to group by (change in value triggers subtotal).
    pub group_by_column: u32,
    /// The function code for SUBTOTAL:
    /// 1: AVERAGE, 2: COUNT, 3: COUNTA, 4: MAX, 5: MIN, 6: PRODUCT,
    /// 7: STDEV, 8: STDEVP, 9: SUM, 10: VAR, 11: VARP
    pub function_code: u32,
    /// The columns (0-based) where SUBTOTAL formulas should be placed.
    pub subtotal_columns: Vec<u32>,
    /// Whether to remove existing subtotals before applying.
    pub replace_existing: bool,
    /// Whether to insert summary row below data (true: default in Excel) or above (false).
    pub summary_below: bool,
    /// Optional: whether to insert page breaks between groups.
    pub page_breaks: bool,
}

impl Default for SubtotalParams {
    fn default() -> Self {
        Self {
            range: CellRange::default(),
            group_by_column: 0,
            function_code: 9, // SUM
            subtotal_columns: Vec::new(),
            replace_existing: true,
            summary_below: true,
            page_breaks: false,
        }
    }
}

/// What-If 分析のシナリオ集 (`<scenarios>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetScenarios {
    pub current: Option<u32>,
    pub show: Option<u32>,
    pub sqref: Option<String>,
    pub scenarios: Vec<SheetScenario>,
}

/// What-If 分析のシナリオ (`<scenario>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetScenario {
    pub name: String,
    pub comment: Option<String>,
    pub user: Option<String>,
    pub locked: bool,
    pub hidden: bool,
    pub input_cells: Vec<ScenarioInputCell>,
}

/// シナリオの変化させるセル (`<inputCells>`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScenarioInputCell {
    /// セル参照（例: "B1"）
    pub r: String,
    /// シナリオにおけるセルの値（文字列形式）
    pub val: String,
    /// 表示形式 ID
    pub num_fmt_id: Option<u32>,
    pub deleted: bool,
}

/// The kind of a sparkline group (`x14:sparklineGroup/@type`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparklineKind {
    #[default]
    Line,
    Column,
    /// Win/loss (`stacked`).
    WinLoss,
}

/// How a sparkline shows an empty cell (`displayEmptyCellsAs`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SparklineEmpty {
    #[default]
    Gap,
    Zero,
    /// The line joins the points either side.
    Span,
}

/// Where a sparkline group's vertical axis ends (`minAxisType`,
/// `maxAxisType`): each sparkline's own data, the group's, or a value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SparklineAxis {
    #[default]
    Individual,
    Group,
    /// `manualMin` / `manualMax`, as written.
    Custom(String),
}

/// One sparkline: the cell it is drawn in and its data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sparkline {
    pub row: u32,
    pub column: u32,
    /// The data's sheet when the reference names one.
    pub sheet: Option<String>,
    pub data: CellRange,
}

/// A group of sparklines sharing their settings (`x14:sparklineGroup`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SparklineGroup {
    pub kind: SparklineKind,
    /// `x14:colorSeries`; without it Excel draws a line black and no
    /// columns or win/loss bars at all.
    pub series: Option<Rgb>,
    /// The colours below likewise: one the group leaves out is not drawn
    /// (Excel for Mac's PDFs of xlsx-XSPK: no markers, no axis).
    pub negative: Option<Rgb>,
    pub axis: Option<Rgb>,
    pub markers_color: Option<Rgb>,
    pub first_color: Option<Rgb>,
    pub last_color: Option<Rgb>,
    pub high_color: Option<Rgb>,
    pub low_color: Option<Rgb>,
    /// The line's width, hundredths of a point (`lineWeight`, 0.75 pt).
    pub line_weight: u32,
    pub markers: bool,
    pub high: bool,
    pub low: bool,
    pub first: bool,
    pub last: bool,
    pub negative_points: bool,
    pub display_x_axis: bool,
    pub empty: SparklineEmpty,
    pub min_axis: SparklineAxis,
    pub max_axis: SparklineAxis,
    pub right_to_left: bool,
    /// `displayHidden="1"`: Plot data in hidden rows and columns (default: false).
    pub display_hidden: bool,
    /// `dateAxis="1"`: Plot data along a date axis (default: false).
    pub date_axis: bool,
    /// Formula for date axis data range (`<xm:f>`), if dateAxis is true.
    pub date_range: Option<String>,
    pub sparklines: Vec<Sparkline>,
}

impl Default for SparklineGroup {
    fn default() -> Self {
        Self {
            kind: SparklineKind::Line,
            series: Some(Rgb(0x376092)),
            negative: Some(Rgb(0xD00000)),
            axis: Some(Rgb(0x000000)),
            markers_color: Some(Rgb(0xD00000)),
            first_color: Some(Rgb(0xD00000)),
            last_color: Some(Rgb(0xD00000)),
            high_color: Some(Rgb(0x0070C0)),
            low_color: Some(Rgb(0xC00000)),
            line_weight: 75,
            markers: false,
            high: false,
            low: false,
            first: false,
            last: false,
            negative_points: false,
            display_x_axis: false,
            empty: SparklineEmpty::Gap,
            min_axis: SparklineAxis::Individual,
            max_axis: SparklineAxis::Individual,
            right_to_left: false,
            display_hidden: false,
            date_axis: false,
            date_range: None,
            sparklines: Vec::new(),
        }
    }
}

/// A table on a sheet (`xl/tables/table*.xml`): its name, its range with
/// the header and totals rows, and its columns' names in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetTable {
    /// The name formulas use (`displayName`).
    pub name: String,
    pub range: CellRange,
    pub header_rows: u32,
    pub totals_rows: u32,
    pub columns: Vec<String>,
    /// Its table style and options (`tableStyleInfo`), if it names one.
    pub style: Option<TableStyleInfo>,
    /// Its filter (`autoFilter`: the ▼ of its headings and what they keep);
    /// `None`: no buttons. The range is the table's without its totals.
    pub filter: Option<AutoFilter>,
    /// Each column's 集計行 (`tableColumn/@totalsRowFunction`,
    /// `@totalsRowLabel`), in the columns' order; empty when none is known.
    pub totals: Vec<TableTotal>,
}

/// A column's cell of a table's 集計行: its function (`sum`, `average`,
/// `count`, `countNums`, `max`, `min`, `stdDev`, `var`, `custom`) or its
/// label.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableTotal {
    pub function: Option<String>,
    pub label: Option<String>,
}

/// A table's style (`tableStyleInfo`): the style's name and which of its
/// parts show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableStyleInfo {
    pub name: String,
    pub first_column: bool,
    pub last_column: bool,
    pub row_stripes: bool,
    pub column_stripes: bool,
}

/// A cell's comment or note.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetComment {
    pub row: u32,
    pub column: u32,
    pub author: String,
    pub text: String,
    /// The text's parts in their own fonts (the `r` elements of `comments.xml`), their texts together `text`; empty for
    /// a plain text.
    pub runs: Vec<CellRun>,
    /// The note's box (its legacy drawing shape); `None` takes the box Excel gives a new note.
    pub rect: Option<NoteRect>,
}

/// A note's box, relative to the top right corner of its cell (EMU): where its top left corner is and its size, as
/// the VML shape's `x:Anchor` and `style` give them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoteRect {
    pub dx: Emu,
    pub dy: Emu,
    pub width: Emu,
    pub height: Emu,
}

impl NoteRect {
    /// The box Excel gives a new note (the legacy drawing's 108 pt x 59.25 pt, a little right of the cell and above its top),
    /// kept in the sheet (not above its top edge) when the cell is at `top` EMU from it.
    pub fn default_for(top: Emu) -> Self {
        let point = crate::EMU_PER_POINT;
        NoteRect { dx: 12 * point, dy: (-8 * point).max(-top), width: 108 * point, height: (59.25 * point as f64) as Emu }
    }
}

/// A threaded comment (`threadedComment`): the first post on a cell and
/// its replies, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadedComment {
    /// The first post's `id`, which the replies' `parentId` name.
    pub id: String,
    pub row: u32,
    pub column: u32,
    pub posts: Vec<ThreadPost>,
    /// Resolved (`done`).
    pub done: bool,
}

/// One post of a thread: who (the person's display name), when (`dT`, as
/// written), and the text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ThreadPost {
    pub author: String,
    pub date: String,
    pub text: String,
}

/// A filter (オートフィルター): the range (its first row the headings)
/// and, by column, what is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoFilter {
    pub range: CellRange,
    pub columns: Vec<(u32, ColumnFilter)>,
}

/// What a filtered column keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColumnFilter {
    /// The rows whose cell shows one of these texts; `""` keeps the blank
    /// cells (`filters/@blank`).
    Values(Vec<String>),
    /// Values and dates by year, month, day, … (`filters` with
    /// `dateGroupItem`s), as Excel's ▼ list of a date column writes them.
    Dates { values: Vec<String>, groups: Vec<DateGroup> },
    /// Above (or below) the column's average (`dynamicFilter`).
    AboveAverage(bool),
    /// One or two comparisons (`customFilters`), both kept (`and`) or
    /// either: an operator (`equal`, `greaterThan`, …) and a value, a
    /// number or text with the wildcards `*`, `?` and `~`.
    Custom { and: bool, conditions: Vec<(String, String)> },
    /// The highest or lowest items, or percent of them (`top10`); the
    /// count as written.
    Top { top: bool, percent: bool, value: String },
    /// A period of dates (`dynamicFilter/@type`: `today`, `thisMonth`,
    /// `lastYear`, `Q1`, `M1`, …).
    Period(String),
    /// The cells filled with a colour, or with text of a colour
    /// (`colorFilter`); `None`: no fill, or the automatic text colour.
    Color { cell: bool, color: Option<Rgb> },
    /// An icon of a conditional formatting icon set (`iconFilter`).
    Icon { icon_set: String, icon_id: u32 },
}

/// A date (or part of one) a date filter keeps (`dateGroupItem`): every
/// date in the year, month, … down to `grouping`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DateGroup {
    /// `year`, `month`, `day`, `hour`, `minute` or `second`.
    pub grouping: String,
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// A cell's (or range's) hyperlink.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hyperlink {
    pub range: CellRange,
    /// A web address or file (the relationship's target).
    pub target: Option<String>,
    /// A place in the workbook (`Sheet1!A1`, a name).
    pub location: Option<String>,
    pub tooltip: Option<String>,
}

/// A data validation rule (`dataValidation`) over its ranges.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Validation {
    pub ranges: Vec<CellRange>,
    /// `list`, `whole`, `decimal`, `date`, `time`, `textLength`, `custom` (`none`: any value, with a message).
    pub kind: String,
    /// `between`, `notBetween`, `equal`, … (not for `list` and `custom`).
    pub operator: String,
    /// The formulas without `=`: a list's items (`"A,B,C"` in quotes, or a
    /// range), the bounds, or the custom formula.
    pub formula1: Option<String>,
    pub formula2: Option<String>,
    pub allow_blank: bool,
    /// A list shows its drop-down (Excel's `showDropDown="1"` hides it).
    pub dropdown: bool,
    /// The message shown when a cell is selected, if any (title, text).
    pub prompt: Option<(String, String)>,
    /// The message for a value it refuses, if shown (style `stop`,
    /// `warning`, `information`; title; text).
    pub error: Option<(String, String, String)>,
}

impl Validation {
    /// The cell the rule's relative references count from: the top-left corner of the rectangle that
    /// holds all of its ranges, whatever their order in `sqref` (Excel writes `sqref="C1:C5 A1:A5"` with
    /// a formula relative to A1; measured with Excel 16.0 build 20527). `None` for a rule with no range.
    /// Every place that reads or moves a rule's formulas takes the base from here.
    pub fn base(&self) -> Option<(u32, u32)> {
        let row = self.ranges.iter().map(|r| r.first_row).min()?;
        let column = self.ranges.iter().map(|r| r.first_column).min()?;
        Some((row, column))
    }
}

/// A conditional format: its ranges and rules.
#[derive(Clone, Debug, Default)]
pub struct ConditionalFormat {
    /// Import identity within a worksheet, retained on updates and cleared on additions.
    /// It links opaque XML to the same rule group; it is not workbook content.
    pub source_index: Option<usize>,
    pub ranges: Vec<CellRange>,
    pub rules: Vec<CfRule>,
}

impl PartialEq for ConditionalFormat {
    fn eq(&self, other: &Self) -> bool { self.ranges == other.ranges && self.rules == other.rules }
}
impl Eq for ConditionalFormat {}

/// A rule of a conditional format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CfRule {
    pub kind: CfKind,
    /// Lower is first.
    pub priority: u32,
    /// `stopIfTrue`: no rule after it applies where it does.
    pub stop: bool,
    /// The format it gives (`dxf`).
    pub style: Option<CfStyle>,
}

/// What a rule tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CfKind {
    /// `cellIs`: the value against one or two formulas (`lessThan`, `between`, …).
    CellIs { operator: String, formulas: Vec<String> },
    /// A formula true for the cell (`expression`, and the text, blank,
    /// error and date rules, whose formula Excel writes): relative to the
    /// first range's top-left cell.
    Expression(String),
    /// `timePeriod`: date-based conditional formatting (yesterday, today, tomorrow, etc.).
    TimePeriod { period: String, formula: String },
    Top10 { rank: u32, percent: bool, bottom: bool },
    AboveAverage { above: bool, equal: bool, std_dev: u32 },
    Unique,
    Duplicate,
    /// Colours at two or three points.
    ColorScale(Vec<(CfValue, crate::drawing::Rgb)>),
    DataBar {
        min: CfValue,
        max: CfValue,
        color: crate::drawing::Rgb,
        gradient: bool,
        negative_color: Option<crate::drawing::Rgb>,
        axis_color: Option<crate::drawing::Rgb>,
        axis_position: Option<DataBarAxisPosition>,
        min_length: Option<u32>,
        max_length: Option<u32>,
        /// The bar's border colour (`x14:borderColor`; `border="1"`): `None` for no border.
        border_color: Option<crate::drawing::Rgb>,
        /// The border of a negative bar (`x14:negativeBorderColor`); the positive one's when `None`.
        negative_border_color: Option<crate::drawing::Rgb>,
        /// Which way the bars grow (`x14:dataBar/@direction`).
        direction: DataBarDirection,
    },
    IconSet {
        set: String,
        values: Vec<CfValue>,
        reverse: bool,
        show_value: bool,
        custom: bool,
        icons: Vec<Option<CfIcon>>,
    },
    /// A rule not drawn yet.
    Other,
}

/// An individual icon specification for a conditional formatting icon set (`x14:cfIcon`).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CfIcon {
    /// The icon set name (e.g. "3TrafficLights1", or "NoIcon" for no icon).
    pub set: String,
    /// Icon index within the set (0-based, or -1 for NoIcon).
    pub id: i32,
}

impl CfIcon {
    /// An icon slot that draws nothing (NoIcon).
    pub fn no_icon() -> Self {
        Self { set: "NoIcon".into(), id: -1 }
    }

    /// An icon slot with a specific set and index.
    pub fn new(set: impl Into<String>, id: i32) -> Self {
        Self { set: set.into(), id }
    }

    /// Whether this icon slot represents "no icon".
    pub fn is_no_icon(&self) -> bool {
        self.id < 0 || self.set == "NoIcon"
    }
}

/// The position of the vertical axis in a conditional formatting data bar (`x14:axisPosition`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DataBarAxisPosition {
    /// Placed automatically based on positive and negative values.
    #[default]
    Automatic,
    /// Placed at the midpoint (50%) of the cell.
    Midpoint,
    /// No axis displayed (bars drawn from left to right regardless).
    None,
}

/// Which way a data bar grows (`x14:dataBar/@direction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DataBarDirection {
    /// With the text (left to right in the languages here).
    #[default]
    Context,
    LeftToRight,
    RightToLeft,
}

impl CfKind {
    /// Create a standard data bar rule with default settings.
    pub fn data_bar(min: CfValue, max: CfValue, color: crate::drawing::Rgb, gradient: bool) -> Self {
        Self::DataBar {
            min,
            max,
            color,
            gradient,
            negative_color: None,
            axis_color: None,
            axis_position: None,
            min_length: None,
            max_length: None,
            border_color: None,
            negative_border_color: None,
            direction: DataBarDirection::Context,
        }
    }

    /// Create a standard icon set rule with default settings.
    pub fn icon_set(set: impl Into<String>, values: Vec<CfValue>, reverse: bool, show_value: bool) -> Self {
        Self::IconSet {
            set: set.into(),
            values,
            reverse,
            show_value,
            custom: false,
            icons: Vec::new(),
        }
    }
}

/// A point of a colour scale, data bar or icon set (`cfvo`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CfValue {
    /// `min`, `max`, `num`, `percent`, `percentile`, `formula`, `autoMin`, `autoMax`.
    pub kind: String,
    pub value: Option<String>,
    /// `gte` (the default) or `gt` for icon sets.
    pub gte: bool,
}

/// A conditional format's format (`dxf`): what it sets.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CfStyle {
    pub color: Option<crate::drawing::Rgb>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<CellUnderline>,
    pub strike: Option<bool>,
    pub fill: Option<crate::drawing::Rgb>,
    pub gradient: Option<CellGradient>,
    pub pattern: Option<(String, crate::drawing::Rgb, crate::drawing::Rgb)>,
    pub vert_align: Option<VerticalPosition>,
    /// Left, right, top, bottom.
    pub borders: [Option<Border>; 4],
    pub number_format: Option<String>,
}

/// Header and footer settings for printing a sheet (`<headerFooter>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetHeaderFooter {
    /// Different header/footer on the first page (`differentFirst="1"`).
    pub different_first: bool,
    /// Different headers/footers for odd and even pages (`differentOddEven="1"`).
    pub different_odd_even: bool,
    /// Scale header and footer with the document (`scaleWithDoc="1"`, default true).
    pub scale_with_doc: bool,
    /// Align header and footer margins with page margins (`alignWithMargins="1"`, default true).
    pub align_with_margins: bool,
    pub odd_header: Option<String>,
    pub odd_footer: Option<String>,
    pub even_header: Option<String>,
    pub even_footer: Option<String>,
    pub first_header: Option<String>,
    pub first_footer: Option<String>,
}

impl SheetHeaderFooter {
    pub fn is_empty(&self) -> bool {
        self.odd_header.is_none()
            && self.odd_footer.is_none()
            && self.even_header.is_none()
            && self.even_footer.is_none()
            && self.first_header.is_none()
            && self.first_footer.is_none()
            && !self.different_first
            && !self.different_odd_even
            && self.scale_with_doc
            && self.align_with_margins
    }
}

impl Default for SheetHeaderFooter {
    fn default() -> Self {
        Self {
            different_first: false,
            different_odd_even: false,
            scale_with_doc: true,
            align_with_margins: true,
            odd_header: None,
            odd_footer: None,
            even_header: None,
            even_footer: None,
            first_header: None,
            first_footer: None,
        }
    }
}

/// How a sheet is printed: its paper, margins, scale and page breaks
/// (`pageSetup`, `pageMargins`, `printOptions`, `headerFooter`, `rowBreaks`, `colBreaks`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetPrint {
    /// The paper's width and height, upright.
    pub paper: (Emu, Emu),
    pub landscape: bool,
    /// The scale in percent.
    pub scale: u32,
    /// Shrunk to fit this many pages across and down (0: as many as it
    /// takes), instead of `scale`.
    pub fit_to: Option<(u32, u32)>,
    /// Left, right, top and bottom margins.
    pub margins: [Emu; 4],
    /// Header and footer margins.
    pub header_margin: Emu,
    pub footer_margin: Emu,
    /// Centred across and down the page.
    pub centered: (bool, bool),
    /// Print grid lines (`gridLines="1"`).
    pub grid_lines: bool,
    /// Print row and column headings (`headings="1"`).
    pub headings: bool,
    /// Print in black and white (`blackAndWhite="1"`).
    pub black_and_white: bool,
    /// Draft quality printing (`draft="1"`).
    pub draft: bool,
    /// How cell errors are printed: "displayed", "blank", "dash", "NA".
    pub cell_errors: Option<String>,
    /// Starting page number for the sheet (`firstPageNumber="N"`).
    pub first_page_number: Option<u32>,
    /// Whether to use `first_page_number` (`useFirstPageNumber="1"`).
    pub use_first_page_number: bool,
    /// Pages go across first, then down (`pageOrder="overThenDown"`);
    /// Excel's default is down, then across.
    pub over_then_down: bool,
    /// Headers and footers.
    pub header_footer: SheetHeaderFooter,
    /// The rows and columns manual page breaks come before (0-based).
    pub row_breaks: Vec<u32>,
    pub column_breaks: Vec<u32>,
    /// The file names Letter (or no paper), is not fitted to pages, and the printer is set for A4: Excel for Windows breaks
    /// the pages where Letter's would and draws them on the A4 paper smaller by the percent its margins give (`letter_on_a4_factor`,
    /// rounded down to a whole percent of the scale), in the middle of the printable height, from the left margin. Read from the file
    /// (only where `letter_on_a4_percent` knows the margins); not saved.
    pub letter_on_a4: bool,
}

/// Why margins cannot be put on a sheet ([`SheetPrint::margins_problem`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarginProblem {
    /// A margin is less than 0.
    Negative,
    /// The margins meet or cross on the paper.
    LargerThanPaper,
}

impl SheetPrint {
    /// A4.
    pub const A4: (Emu, Emu) = (210 * 36_000, 297 * 36_000);
    /// はがき (100 x 148 mm).
    pub const HAGAKI: (Emu, Emu) = (100 * 36_000, 148 * 36_000);
    /// 往復はがき (200 x 148 mm).
    pub const OFUKU_HAGAKI: (Emu, Emu) = (200 * 36_000, 148 * 36_000);

    /// The paper's width and height as printed (turned when landscape).
    pub fn page_size(&self) -> (Emu, Emu) {
        if self.landscape { (self.paper.1, self.paper.0) } else { self.paper }
    }

    /// What is wrong with the margins, or `None` when the page can hold them (#406: the one check of the page setup dialog, the 余白 presets, the ruler
    /// and MCP's xlsx_set_page_setup). A margin is not negative, and the left and right (the top and bottom) margins together leave some of the
    /// paper as printed (`page_size`) between them; the header and footer margins are within the paper's height. A header margin larger than the
    /// top margin is not wrong: Excel takes it and prints the header over the cells.
    pub fn margins_problem(&self) -> Option<MarginProblem> {
        let [left, right, top, bottom] = self.margins;
        if [left, right, top, bottom, self.header_margin, self.footer_margin].iter().any(|&m| m < 0) {
            return Some(MarginProblem::Negative);
        }
        let (width, height) = self.page_size();
        if left + right >= width || top + bottom >= height || self.header_margin >= height || self.footer_margin >= height {
            return Some(MarginProblem::LargerThanPaper);
        }
        None
    }

    /// What `letter_on_a4` draws Letter's pages at on the A4 paper, as a fraction of the scale (0.95 for 95 %), by the sum of the left and right
    /// margins across the paper's short side (`letter_on_a4_percent`); `None` when the page is not laid out as Letter's on A4: not `letter_on_a4`, or fitted to pages (`fit_to`:
    /// Excel lays a fitted sheet out on the A4 paper itself and does not shrink it, at every sum of 0 to 6.9 in:
    /// test/fixtures/office-truth/2026-12-07-364-map-paper-size-fit.tsv). The one place that says whether a page is Letter's on A4.
    pub fn letter_on_a4_factor(&self) -> Option<f64> {
        if !self.letter_on_a4 || self.fit_to.is_some() {
            return None;
        }
        // (The margins across the paper's short side: the left and right ones upright, the top and bottom ones landscape. Excel 365's PDFs of a landscape sheet with the
        // top and bottom margins 0.25 in and the left and right 0.7 in print at 96 %, 0.75 and 0.7 at 95 %: test/fixtures/office-truth/2026-12-09-364-letter-on-a4-place.tsv.)
        let across = if self.landscape { self.margins[2] + self.margins[3] } else { self.margins[0] + self.margins[1] };
        letter_on_a4_percent(across).map(|p| f64::from(p) / 100.0)
    }
}

/// GitHub issue #364, an exception the user allowed (docs/rule/measuredConstantsRule.md, 12-07; the mechanism is Excel's option MapPaperSize, but no formula was
/// found): the whole percent Excel for Windows draws a sheet laid out for Letter (a `<pageSetup>` with no size, or `paperSize="1"`) at on the A4 paper of an A4
/// region, by the sum of the left and right margins. Each row is (from, to, percent), the sums in hundredths of an inch, both ends measured: Excel for Windows 365
/// 16.0.20625.20174 on a development PC, 2026-12-07, A4 region, MapPaperSize on (the default), workbooks of scripts/corpus/gen_map_paper_364.py (150 x 20 bordered cells,
/// Calibri 11, top and bottom margins 0.75 in, upright, 100 %), PDFs of scripts/corpus/excel_print_364_win.ps1 -Files read by scripts/corpus/excel_map_paper_364.py
/// (the column pitch over the same sheet's on A4: 60.493 pt). The rows, with each PDF's SHA-256: test/fixtures/office-truth/2026-12-07-364-map-paper-size.tsv.
/// The sums were measured every 0.1 in from 0 to 2, every 0.05 in from 2.5 to 7.5, and every 0.01 in on both sides of each step. The top and bottom margins,
/// landscape (with the top and bottom margins' sum the same: landscape takes that sum, `letter_on_a4_factor`) and `paperSize="1"` did not change the percent; a scale of 80 % printed at 76 % (the percent of the scale, rounded down).
const LETTER_ON_A4_PERCENT: [(u32, u32, u32); 12] = [
    (0, 79, 96),
    (80, 278, 95),
    (279, 397, 94),
    (398, 476, 93),
    (477, 533, 92),
    (534, 575, 91),
    (576, 609, 90),
    (610, 635, 89),
    (636, 657, 88),
    (658, 675, 87),
    (676, 690, 86),
    (691, 700, 85),
];

/// The percent of `LETTER_ON_A4_PERCENT` for the sum of the left and right margins `left_right`; `None` for a sum no row measured (past 7 in, or between two
/// rows: the table is not interpolated, #364 R5).
pub fn letter_on_a4_percent(left_right: Emu) -> Option<u32> {
    let hundredths = left_right as f64 * 100.0 / crate::geometry::EMU_PER_INCH as f64;
    LETTER_ON_A4_PERCENT.iter().find(|(from, to, _)| hundredths >= f64::from(*from) - 1e-6 && hundredths <= f64::from(*to) + 1e-6).map(|(_, _, p)| *p)
}

/// GitHub issue #364, the other exception the user allowed (docs/rule/measuredConstantsRule.md, 12-07; no formula was found): Excel for Windows prints the last baseline of a cell
/// aligned to the bottom `round(S * d)` printer pixels (1/600 in) over the cell's bottom, where `d` is the screen pixels the cell font's line has under its baseline (96 dpi) and `S`
/// depends on the workbook's Normal font and size, not on the cell's font or the row's height (5.67 to 7.5; ＭＳ Ｐゴシック 11 is 7, the `ceil(600 / 96)` this was before).
/// Each row is (Normal font, size in points, S), with the interval of S every measured gap allows in its comment. Measured: Excel for Windows 365 16.0.20625.20174 on a development PC,
/// 2026-12-07, A4, the default margins, one workbook per Normal font and size of scripts/corpus/excel_print_364_win.ps1 -Normals (10 rows of 80 pt, "Ag" aligned to the
/// bottom in Arial 8, 11, 14, 18, 24, 36 and 48, Times New Roman 36, ＭＳ Ｐゴシック 36 and 游ゴシック 36, a thin border under each), the gaps read by
/// scripts/corpus/excel_print_scale_364.py (test/fixtures/office-truth/2026-12-07-364-print-scale-s.tsv, with each PDF's SHA-256), the rows made by
/// scripts/corpus/print_scale_s_364.py (the simplest fraction in the interval). Rows of 60, 120 and 200 pt gave the same gaps for Calibri 11 and ＭＳ Ｐゴシック 11. A font or
/// size not here is not guessed (`print_scale_s` gives `None`, #364 R5 and R6).
const PRINT_SCALE_S: [(&str, f64, f64); 103] = [
    ("ＭＳ Ｐゴシック", 9.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("ＭＳ Ｐゴシック", 10.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ Ｐゴシック", 10.5, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ Ｐゴシック", 11.0, 7.0), // 6.9773 to 7.0227 // i18n-ok (typeface names)
    ("ＭＳ Ｐゴシック", 12.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("ＭＳ Ｐゴシック", 14.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 9.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 10.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 10.5, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 11.0, 7.0), // 6.9773 to 7.0227 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 12.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("ＭＳ ゴシック", 14.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 9.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 10.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 10.5, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 11.0, 7.0), // 6.9773 to 7.0227 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 12.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("ＭＳ Ｐ明朝", 14.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("MS UI Gothic", 9.0, 6.3333), // 6.3214 to 6.3409
    ("MS UI Gothic", 10.0, 6.6667), // 6.6591 to 6.6786
    ("MS UI Gothic", 10.5, 6.6667), // 6.6591 to 6.6786
    ("MS UI Gothic", 11.0, 7.0), // 6.9773 to 7.0227
    ("MS UI Gothic", 12.0, 7.3333), // 7.3214 to 7.3409
    ("MS UI Gothic", 14.0, 6.0), // 5.9773 to 6.0227
    ("BIZ UDゴシック", 9.0, 5.6667), // 5.6591 to 5.6786 // i18n-ok (typeface names)
    ("BIZ UDゴシック", 10.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("BIZ UDゴシック", 10.5, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDゴシック", 11.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDゴシック", 12.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("BIZ UDゴシック", 14.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 9.0, 5.6667), // 5.6591 to 5.6786 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 10.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 10.5, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 11.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 12.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("BIZ UDPゴシック", 14.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 9.0, 5.6667), // 5.6591 to 5.6786 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 10.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 10.5, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 11.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 12.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("BIZ UD明朝 Medium", 14.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 9.0, 5.6667), // 5.6591 to 5.6786 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 10.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 10.5, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 11.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 12.0, 6.6667), // 6.6591 to 6.6786 // i18n-ok (typeface names)
    ("BIZ UDP明朝 Medium", 14.0, 7.3333), // 7.3214 to 7.3409 // i18n-ok (typeface names)
    ("Calibri", 9.0, 7.0), // 6.9773 to 7.0227
    ("Calibri", 10.0, 7.5), // 7.5000 to 7.5227
    ("Calibri", 10.5, 6.4), // 6.3929 to 6.4167
    ("Calibri", 11.0, 6.6), // 6.5833 to 6.6071
    ("Calibri", 12.0, 7.0), // 6.9773 to 7.0227
    ("Calibri", 14.0, 6.5), // 6.5000 to 6.5227
    ("メイリオ", 9.0, 6.5714), // 6.5682 to 6.5833 // i18n-ok (typeface names)
    ("メイリオ", 10.0, 6.25), // 6.2500 to 6.2917 // i18n-ok (typeface names)
    ("メイリオ", 10.5, 6.5), // 6.5000 to 6.5227 // i18n-ok (typeface names)
    ("メイリオ", 11.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("メイリオ", 12.0, 6.4444), // 6.4318 to 6.4500 // i18n-ok (typeface names)
    ("メイリオ", 14.0, 6.6), // 6.5833 to 6.6071 // i18n-ok (typeface names)
    ("Meiryo UI", 9.0, 7.25), // 7.2500 to 7.2917
    ("Meiryo UI", 10.0, 6.0), // 5.9773 to 6.0227
    ("Meiryo UI", 10.5, 6.2), // 6.1786 to 6.2045
    ("Meiryo UI", 11.0, 6.6), // 6.5833 to 6.6071
    ("Meiryo UI", 12.0, 7.0), // 6.9773 to 7.0227
    ("Meiryo UI", 14.0, 6.6667), // 6.6591 to 6.6786
    ("游ゴシック", 9.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("游ゴシック", 10.0, 6.4286), // 6.4167 to 6.4318 // i18n-ok (typeface names)
    ("游ゴシック", 10.5, 6.8571), // 6.8500 to 6.8750 // i18n-ok (typeface names)
    ("游ゴシック", 11.0, 6.1429), // 6.1250 to 6.1500 // i18n-ok (typeface names)
    ("游ゴシック", 12.0, 6.375), // 6.3750 to 6.3864 // i18n-ok (typeface names)
    ("游ゴシック", 14.0, 5.9), // 5.8929 to 5.9167 // i18n-ok (typeface names)
    ("游ゴシック Medium", 9.0, 5.8571), // 5.8500 to 5.8750 // i18n-ok (typeface names)
    ("游ゴシック Medium", 10.0, 6.4286), // 6.4167 to 6.4318 // i18n-ok (typeface names)
    ("游ゴシック Medium", 10.5, 6.7143), // 6.7083 to 6.7500 // i18n-ok (typeface names)
    ("游ゴシック Medium", 11.0, 6.8571), // 6.8500 to 6.8750 // i18n-ok (typeface names)
    ("游ゴシック Medium", 12.0, 6.5), // 6.5000 to 6.5227 // i18n-ok (typeface names)
    ("游ゴシック Medium", 14.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    ("游明朝", 9.0, 6.0), // 5.9773 to 6.0227 // i18n-ok (typeface names)
    // ＭＳ 明朝 9: GitHub issue #189 (2026-12-08, the same probe, s-102; the Normal font of test/editing/xlsx-furigana-alignments.xlsx).
    ("ＭＳ 明朝", 9.0, 6.3333), // 6.3214 to 6.3409 // i18n-ok (typeface names)
    ("游明朝", 10.0, 6.4286), // 6.4167 to 6.4318 // i18n-ok (typeface names)
    ("游明朝", 10.5, 6.8571), // 6.8500 to 6.8750 // i18n-ok (typeface names)
    ("游明朝", 11.0, 7.0), // 6.9773 to 7.0227 // i18n-ok (typeface names)
    ("游明朝", 12.0, 6.5), // 6.5000 to 6.5227 // i18n-ok (typeface names)
    ("游明朝", 14.0, 5.9), // 5.8929 to 5.9167 // i18n-ok (typeface names)
    ("Aptos", 9.0, 7.5), // 7.5000 to 7.5227
    ("Aptos", 10.0, 6.4), // 6.3929 to 6.4167
    ("Aptos", 10.5, 6.6), // 6.5833 to 6.6071
    ("Aptos", 11.0, 6.8), // 6.7955 to 6.8214
    ("Aptos", 12.0, 7.2), // 7.1786 to 7.2045
    ("Aptos", 14.0, 6.8371), // 6.8333 to 6.8409
    ("Arial", 9.0, 6.0), // 5.9773 to 6.0227
    ("Arial", 10.0, 6.5), // 6.5000 to 6.5227
    ("Arial", 10.5, 7.0), // 6.9773 to 7.0227
    ("Arial", 11.0, 7.0), // 6.9773 to 7.0227
    ("Arial", 12.0, 7.5), // 7.5000 to 7.5227
    ("Arial", 14.0, 6.8), // 6.7955 to 6.8214
    ("Times New Roman", 9.0, 6.5), // 6.5000 to 6.5227
    ("Times New Roman", 10.0, 7.0), // 6.9773 to 7.0227
    ("Times New Roman", 10.5, 7.25), // 7.2500 to 7.2917
    ("Times New Roman", 11.0, 6.0), // 5.9773 to 6.0227
    ("Times New Roman", 12.0, 6.4), // 6.3929 to 6.4167
    ("Times New Roman", 14.0, 6.0), // 5.9773 to 6.0227
];

/// `S` of `PRINT_SCALE_S` for the Normal font `normal_font` at `size_pt`; `None` for a font or a size not measured (no interpolation, #364 R5).
pub fn print_scale_s(normal_font: &str, size_pt: f64) -> Option<f64> {
    let name = normal_font.trim();
    PRINT_SCALE_S.iter().find(|(font, size, _)| *font == name && (size - size_pt).abs() < 1e-6).map(|(_, _, s)| *s)
}

impl Default for SheetPrint {
    /// Excel's defaults: A4 upright at 100%, with the "Normal" margins
    /// (0.7 inch at the sides, 0.75 inch at the top and bottom, 0.3 inch for header/footer).
    fn default() -> Self {
        let inch = crate::geometry::EMU_PER_INCH;
        Self {
            paper: Self::A4,
            landscape: false,
            scale: 100,
            fit_to: None,
            margins: [inch * 7 / 10, inch * 7 / 10, inch * 3 / 4, inch * 3 / 4],
            header_margin: inch * 3 / 10,
            footer_margin: inch * 3 / 10,
            centered: (false, false),
            grid_lines: false,
            headings: false,
            black_and_white: false,
            draft: false,
            cell_errors: None,
            first_page_number: None,
            use_first_page_number: false,
            over_then_down: false,
            header_footer: SheetHeaderFooter::default(),
            row_breaks: Vec::new(),
            column_breaks: Vec::new(),
            letter_on_a4: false,
        }
    }
}

impl Sheet {
    /// A copy of the sheet without its lists of numbers per row or column (the sizes, the rows' and columns' identifiers, the rows measured, declared
    /// and printed) and without its workbook context, and the bytes those lists hold: the undo history counts them by their length, the context on
    /// its own (`command::context_bytes`) and the rest of the sheet by its `Debug` text (`command::sheet_bytes`: written out, a sheet of a million
    /// rows was tens of milliseconds of every edit, 12-07). The copy shares the cells.
    pub(crate) fn without_number_lists(&self) -> (Sheet, usize) {
        let mut bare = self.clone();
        bare.book_context = SheetBookContext::default();
        let lists = std::mem::size_of_val(&*std::mem::take(&mut bare.columns))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.rows))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.measured_rows.0))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.row_ids.0))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.column_ids.0))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.declared_rows.0))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.printed_text_extra.0))
            + std::mem::size_of_val(&*std::mem::take(&mut bare.printed_font_sizes.0));
        (bare, lists)
    }

    /// The ids made when rows or columns are inserted begin here (the ids of the rows the sheet had are `position + 1`, below it).
    pub const FRESH_LINE_ID: u32 = 1 << 31;

    fn line_ids(&self, axis: ibis_calc::formula::Axis) -> &Vec<u32> {
        match axis {
            ibis_calc::formula::Axis::Rows => &self.row_ids.0,
            ibis_calc::formula::Axis::Columns => &self.column_ids.0,
        }
    }

    /// The inner id of the row (or column) at `index`: it stays with the row when rows are inserted or deleted before it.
    pub fn line_id(&self, axis: ibis_calc::formula::Axis, index: u32) -> u32 {
        self.line_ids(axis).get(index as usize).copied().unwrap_or(index + 1)
    }

    /// Where the row (or column) with the inner id `id` is now; `None` when it was deleted.
    pub fn line_index(&self, axis: ibis_calc::formula::Axis, id: u32) -> Option<u32> {
        let ids = self.line_ids(axis);
        if let Some(at) = ids.iter().position(|&x| x == id) {
            return Some(at as u32);
        }
        // A row past the ones that have ids is where its id says (nothing moved it).
        (id < Self::FRESH_LINE_ID && (id as usize) > ids.len()).then(|| id - 1)
    }

    // FORMULA DISCLOSURE: whether a formula may leave the sheet (to the screen, the clipboard, MCP, a search) is decided only by
    // `formula_is_hidden` (数式を表示しない on a protected sheet). Every code that hands a formula's text to a person or another
    // program takes it from `visible_formula`, `shown_formula` or `copy_of`, never from `cell.formula` itself. Saving the file keeps the
    // formula (the file must round-trip). `tests/formula_disclosure.rs` fails when a new path reads `.formula` without going through here.

    /// Whether worksheet protection hides this cell's formula.
    pub fn formula_is_hidden(&self, cell: &SheetCell) -> bool {
        self.protection.is_some()
            && self.styles.get(cell.style as usize).is_some_and(|style| style.formula_hidden)
    }

    /// The stored formula, if the worksheet permits displaying it.
    pub fn visible_formula<'a>(&self, cell: &'a SheetCell) -> Option<&'a str> {
        if self.formula_is_hidden(cell) {
            None
        } else {
            cell.formula.as_deref()
        }
    }

    /// The formula of the cell at (`row`, `column`) as Excel's bar and an edit
    /// show it: a this-row reference of the table the cell is in is `[@Qty]`.
    fn formula_shown(&self, row: u32, column: u32, formula: &str) -> String {
        let table = self.tables.iter().find(|t| t.range.first_row <= row && row <= t.range.last_row && t.range.first_column <= column && column <= t.range.last_column).map(|t| t.name.as_str());
        ibis_calc::formula::this_row_to_display(formula, table)
    }

    /// The cell's formula as the formula bar, an edit and the "show formulas" view show it, with its `=`; `None` when the cell has
    /// none or the sheet hides it.
    pub fn shown_formula(&self, cell: &SheetCell) -> Option<String> {
        self.visible_formula(cell).map(|f| format!("={}", self.formula_shown(cell.row, cell.column, f)))
    }

    /// A copy of the cell for the clipboard: a hidden formula is left out and only the value goes (as Excel pastes it).
    pub fn copy_of(&self, cell: &SheetCell) -> SheetCell {
        let mut copy = cell.clone();
        if self.formula_is_hidden(cell) {
            copy.formula = None;
        }
        copy
    }

    /// The cell at a row and column, if it holds a value or a format.
    pub fn cell(&self, row: u32, column: u32) -> Option<&SheetCell> {
        self.cells.binary_search_by_key(&(row, column), |c| (c.row, c.column)).ok().map(|i| &self.cells[i])
    }

    /// The cells (in row-major order) of rows `first_row..=last_row`: found by bisection, so the cost follows the rows asked for
    /// and not the number of cells in the sheet.
    pub fn cells_in_rows(&self, first_row: u32, last_row: u32) -> &[SheetCell] {
        let start = self.cells.partition_point(|c| c.row < first_row);
        let end = self.cells.partition_point(|c| c.row <= last_row);
        &self.cells[start..end.max(start)]
    }

    /// The comment at a row and column, if one exists.
    pub fn comment_at(&self, row: u32, column: u32) -> Option<&SheetComment> {
        self.comments.iter().find(|c| c.row == row && c.column == column)
    }

    /// The threaded comment at a row and column, if one exists.
    pub fn thread_at(&self, row: u32, column: u32) -> Option<&ThreadedComment> {
        self.threads.iter().find(|t| t.row == row && t.column == column)
    }

    /// The mutable threaded comment at a row and column, if one exists.
    pub fn thread_at_mut(&mut self, row: u32, column: u32) -> Option<&mut ThreadedComment> {
        self.threads.iter_mut().find(|t| t.row == row && t.column == column)
    }

    /// The merged range whose area holds this cell.
    pub fn merge_at(&self, row: u32, column: u32) -> Option<CellRange> {
        self.merges
            .iter()
            .find(|m| (m.first_row..=m.last_row).contains(&row) && (m.first_column..=m.last_column).contains(&column))
            .copied()
    }

    /// The column and row at a point (EMU from the sheet's top-left).
    pub fn cell_at(&self, x: Emu, y: Emu) -> Option<(u32, u32)> {
        self.cell_at_zoom(x, y, 1.0)
    }

    /// The column and row at a point (zoom-normalized EMU from the sheet's top-left) on screen at `zoom`.
    pub fn cell_at_zoom(&self, x: Emu, y: Emu, zoom: f64) -> Option<(u32, u32)> {
        if x < 0 || y < 0 {
            return None;
        }
        let col_offsets = self.zoomed_column_offsets(zoom);
        let last_x = *col_offsets.last().unwrap_or(&0);
        let col = if x < last_x {
            col_offsets.partition_point(|o| *o <= x).saturating_sub(1) as u32
        } else {
            let def = self.zoomed_default_column(zoom).max(1);
            let extra = (x - last_x) / def;
            ((col_offsets.len().saturating_sub(1)) as u64 + extra as u64).min(16_383) as u32
        };

        let row_offsets = self.zoomed_row_offsets(zoom);
        let last_y = *row_offsets.last().unwrap_or(&0);
        let row = if y < last_y {
            row_offsets.partition_point(|o| *o <= y).saturating_sub(1) as u32
        } else {
            let def = self.zoomed_default_row(zoom).max(1);
            let extra = (y - last_y) / def;
            ((row_offsets.len().saturating_sub(1)) as u64 + extra as u64).min(1_048_575) as u32
        };
        Some((col, row))
    }

    /// Offsets of the columns' left edges, with the total width at the end.
    pub fn column_offsets(&self) -> std::sync::Arc<[Emu]> {
        offsets_cached(&self.columns)
    }

    /// The offset of the top edge of row `index` (the total height when it is past the last stored row): what `row_offsets()[index]` is, without making the vector (a sheet of a million rows made one on every frame).
    pub fn row_offset(&self, index: usize) -> Emu {
        offset_at(&self.rows, index)
    }

    /// The offset of the left edge of column `index` (as `row_offset`).
    pub fn column_offset(&self, index: usize) -> Emu {
        offset_at(&self.columns, index)
    }

    /// Whether the row is as high as a row can be, where fitting a row to its text stops (in the printed layout too: `printed_rows_at_limit`).
    pub fn row_at_limit(&self, row: u32) -> bool {
        let limit = (crate::sheet_limits::MAX_ROW_HEIGHT_PT * crate::EMU_PER_POINT as f64) as Emu;
        self.printed_rows_at_limit.contains(&row) || self.rows.get(row as usize).is_some_and(|&height| height >= limit)
    }

    /// Offsets of the rows' top edges, with the total height at the end.
    pub fn row_offsets(&self) -> std::sync::Arc<[Emu]> {
        offsets_cached(&self.rows)
    }

    /// Default row height in zoom-normalized EMU at screen `zoom` (`screen_zoomed_step`, K0259).
    pub fn zoomed_default_row(&self, zoom: f64) -> Emu {
        screen_zoomed_step(self.default_row, zoom)
    }

    /// Default column width in zoom-normalized EMU at screen `zoom` (`screen_zoomed_step`, K0259).
    pub fn zoomed_default_column(&self, zoom: f64) -> Emu {
        screen_zoomed_step(self.default_column, zoom)
    }

    /// Offsets of the rows' top edges in zoom-normalized EMU at screen `zoom` (K0259).
    /// Returns `row_offsets()` with zero allocation when `zoom` is 100%.
    pub fn zoomed_row_offsets(&self, zoom: f64) -> std::sync::Arc<[Emu]> {
        zoomed_offsets_cached(&self.rows, zoom)
    }

    /// Offsets of the columns' left edges in zoom-normalized EMU at screen `zoom` (K0259).
    /// Returns `column_offsets()` with zero allocation when `zoom` is 100%.
    pub fn zoomed_column_offsets(&self, zoom: f64) -> std::sync::Arc<[Emu]> {
        zoomed_offsets_cached(&self.columns, zoom)
    }

    /// Offset of row `index` (including default rows past `self.rows.len()`) in zoom-normalized EMU at screen `zoom`.
    pub fn zoomed_row_offset(&self, index: usize, zoom: f64) -> Emu {
        zoomed_offset_at(&self.rows, self.default_row, index, zoom)
    }

    /// Offset of column `index` (including default columns past `self.columns.len()`) in zoom-normalized EMU at screen `zoom`.
    pub fn zoomed_column_offset(&self, index: usize, zoom: f64) -> Emu {
        zoomed_offset_at(&self.columns, self.default_column, index, zoom)
    }

    /// Project a shape's 100%-zoom model frame into screen-zoomed EMU at `zoom` (K0259).
    ///
    /// - `twoCellAnchor` shapes (regardless of `editAs`, matching Windows Excel 365) map both corners
    ///   onto the zoomed integer-pixel grid while preserving unscaled in-cell offsets (clamped to cell extent).
    /// - `oneCellAnchor` shapes map only their top-left corner onto the zoomed grid and keep their fixed `width`/`height`.
    /// - `absoluteAnchor` (`ObjectPlacement::Free` without `twoCellAnchor`) and the `Sheet` itself stay unchanged.
    pub fn zoomed_shape_frame(
        &self,
        sheet_frame: crate::geometry::EmuRect,
        slide: &crate::model::Slide,
        shape: &crate::model::Shape,
        zoom: f64,
    ) -> crate::geometry::EmuRect {
        if !zoom.is_finite() || zoom <= 0.0 || (zoom - 1.0).abs() < 1e-6 {
            return shape.frame;
        }
        if matches!(shape.kind, crate::model::ShapeKind::Sheet(_) | crate::model::ShapeKind::Page { .. }) {
            return shape.frame;
        }
        let two_cell = slide.shape_two_cell.contains(&shape.id);
        let placement = slide.shape_placements.get(&shape.id).copied().unwrap_or_default();
        if !two_cell && placement == crate::model::ObjectPlacement::Free {
            return shape.frame;
        }
        let base_xs = self.column_offsets();
        let base_ys = self.row_offsets();
        let zoom_xs = self.zoomed_column_offsets(zoom);
        let zoom_ys = self.zoomed_row_offsets(zoom);
        let z_def_col = self.zoomed_default_column(zoom);
        let z_def_row = self.zoomed_default_row(zoom);

        let f = shape.frame;
        let x0 = remap_axis_to_zoom(f.x, sheet_frame.x, &base_xs, self.default_column, &zoom_xs, z_def_col);
        let y0 = remap_axis_to_zoom(f.y, sheet_frame.y, &base_ys, self.default_row, &zoom_ys, z_def_row);
        if two_cell {
            let x1 = remap_axis_to_zoom(f.right(), sheet_frame.x, &base_xs, self.default_column, &zoom_xs, z_def_col);
            let y1 = remap_axis_to_zoom(f.bottom(), sheet_frame.y, &base_ys, self.default_row, &zoom_ys, z_def_row);
            crate::geometry::EmuRect::new(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0))
        } else {
            crate::geometry::EmuRect::new(x0, y0, f.width, f.height)
        }
    }

    /// The cell the position (`x`, `y`), in EMU from the top left of the sheet, is in: (column, the offset in it) and (row, the offset in it). Past the sizes the sheet stores (the rows and
    /// columns after the last one it holds data or a size for) the default ones go on, as `cell_bounds_emu` has them: a picture put at row 300 of a sheet that stores 20 rows is in row 300,
    /// not in the last stored row (the anchors of a saved file had the row 0 or the last stored one: GitHub-less report of 2026-12-01). The index stops at the last column and row of the sheet.
    pub fn locate_emu(&self, x: Emu, y: Emu) -> ((u32, Emu), (u32, Emu)) {
        (locate_in(&self.column_offsets(), self.default_column, x, 16_384), locate_in(&self.row_offsets(), self.default_row, y, 1_048_576))
    }

    /// Whether the row is hidden (height is 0 or recorded in hidden_rows).
    pub fn is_row_hidden(&self, row: u32) -> bool {
        self.rows.get(row as usize) == Some(&0) || self.hidden_rows.contains_key(&row)
    }

    /// Whether the column is hidden (width is 0 or recorded in hidden_columns).
    pub fn is_col_hidden(&self, col: u32) -> bool {
        self.columns.get(col as usize) == Some(&0) || self.hidden_columns.contains_key(&col)
    }

    /// The EMU bounds of cell `(column, row)`.
    pub fn cell_bounds_emu(&self, column: u32, row: u32) -> crate::geometry::EmuRect {
        let xs = self.column_offsets();
        let ys = self.row_offsets();
        let col = column as usize;
        let r = row as usize;
        let x_at = |idx: usize| -> Emu {
            if idx < xs.len() {
                xs[idx]
            } else {
                let last = xs.last().copied().unwrap_or(0);
                last + (idx - xs.len().saturating_sub(1)) as i64 * self.default_column
            }
        };
        let y_at = |idx: usize| -> Emu {
            if idx < ys.len() {
                ys[idx]
            } else {
                let last = ys.last().copied().unwrap_or(0);
                last + (idx - ys.len().saturating_sub(1)) as i64 * self.default_row
            }
        };
        let x0 = x_at(col);
        let x1 = x_at(col + 1);
        let y0 = y_at(r);
        let y1 = y_at(r + 1);
        crate::geometry::EmuRect::new(x0, y0, (x1 - x0).max(1), (y1 - y0).max(1))
    }

    /// The picture in cell `(column, row)`, if any.
    pub fn cell_image_at(&self, row: u32, column: u32) -> Option<&CellImage> {
        self.cell_images.iter().find(|i| i.row == row && i.column == column)
    }
}

/// The index and the offset in it of the position `v` among the edges `offsets` (the edges of the stored sizes, the total at the end), the `default` size going on after them, up to `limit` indexes.
fn locate_in(offsets: &[Emu], default: Emu, v: Emu, limit: u32) -> (u32, Emu) {
    let v = v.max(0);
    let stored = offsets.len().saturating_sub(1);
    let total = offsets.last().copied().unwrap_or(0);
    let (index, start) = if v >= total {
        let default = default.max(1);
        (stored as i64 + (v - total) / default, total + (v - total) / default * default)
    } else {
        // The last edge at or before `v`: a row of no height (hidden) has the same edge as the next, and the position is in the visible one.
        let i = offsets.partition_point(|&o| o <= v).saturating_sub(1);
        (i as i64, offsets[i])
    };
    if index >= limit as i64 {
        let last = limit as i64 - 1;
        let first_of_last = total + (last - stored as i64).max(0) * default.max(1);
        return (limit - 1, (v - first_of_last).max(0));
    }
    (index as u32, v - start)
}

/// The offsets of a list of sizes, kept: a frame asks for those of the same rows many times (every layout, every paint), and a sheet of a million rows made the 8 MB vector each time (issue #203).
/// The sizes are kept with the offsets and compared (one `memcmp`) so that a changed height gives new offsets; a list of up to a few hundred sizes is made again, which is as cheap.
fn offsets_cached(sizes: &[Emu]) -> std::sync::Arc<[Emu]> {
    use std::cell::RefCell;
    use std::sync::Arc;
    const KEPT: usize = 8;
    const MIN_LEN: usize = 512;
    ibis_tls::thread_local! {
        static CACHE: RefCell<Vec<(Vec<Emu>, Arc<[Emu]>)>> = const { RefCell::new(Vec::new()) };
    }
    if sizes.len() < MIN_LEN {
        return offsets(sizes).into();
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(i) = cache.iter().position(|(kept, _)| kept.as_slice() == sizes) {
            let hit = cache.remove(i);
            let offsets = hit.1.clone();
            cache.insert(0, hit);
            return offsets;
        }
        let made: Arc<[Emu]> = offsets(sizes).into();
        cache.insert(0, (sizes.to_vec(), made.clone()));
        cache.truncate(KEPT);
        made
    })
}

fn offset_at(sizes: &[Emu], index: usize) -> Emu {
    sizes.iter().take(index).fold(0, |at: Emu, size| at.saturating_add(*size))
}

fn offsets(sizes: &[Emu]) -> Vec<Emu> {
    // limit-ok: sized by what is already in memory (a table, a sheet, the commands given), not by a number a file declares
    let mut out = Vec::with_capacity(sizes.len() + 1);
    let mut at: Emu = 0;
    out.push(0);
    for size in sizes {
        at = at.saturating_add(*size);
        out.push(at);
    }
    out
}

/// Windows Excel 365 screen zoom quantization for one row height or column width (EMU, K0259).
///
/// Measured across 26 visible Windows Excel 365 captures (5 row heights: 15.0/19.5/20.0/20.1/20.25 pt
/// x 6 zooms: 50%/95%/100%/125%/150%/200% at 96 dpi):
/// - At 100%, Excel lays each row/column out at whole 96 dpi pixels (`px_100 = round(emu / 9525)`).
/// - At screen `zoom`, Excel scales that integer pixel count and rounds half-up to whole screen pixels:
///   `px_zoom = floor(px_100 * zoom + 0.5)` (at least 1 px for non-zero sizes; hidden 0 stays 0).
/// - Returning `round(px_zoom * 9525 / zoom)` expresses the zoomed step in zoom-normalized EMU so the grid
///   and `twoCellAnchor` shapes share the continuous coordinate space of `oneCellAnchor` pictures.
pub fn screen_zoomed_step(emu: Emu, zoom: f64) -> Emu {
    if emu <= 0 || !zoom.is_finite() || zoom <= 0.0 || (zoom - 1.0).abs() < 1e-6 {
        return emu;
    }
    const SCREEN_PIXEL_EMU: f64 = crate::geometry::EMU_PER_INCH as f64 / 96.0;
    let px_100 = (emu as f64 / SCREEN_PIXEL_EMU).round();
    if px_100 <= 0.0 {
        return emu;
    }
    // +1e-6 guards exact half-integers (e.g. 26 * 1.25 = 32.5, 27 * 1.50 = 40.5) against f32 zoom noise.
    let px_zoom = (px_100 * zoom + 0.5 + 1e-6).floor().max(1.0);
    (px_zoom * SCREEN_PIXEL_EMU / zoom).round() as Emu
}

fn zoomed_offsets(sizes: &[Emu], zoom: f64) -> Vec<Emu> {
    // limit-ok: sized by what is already in memory (a sheet's stored rows/columns), not by a file-declared count
    let mut out = Vec::with_capacity(sizes.len() + 1);
    let mut at: Emu = 0;
    out.push(0);
    for &size in sizes {
        at = at.saturating_add(screen_zoomed_step(size, zoom));
        out.push(at);
    }
    out
}

fn zoomed_offsets_cached(sizes: &[Emu], zoom: f64) -> std::sync::Arc<[Emu]> {
    if !zoom.is_finite() || zoom <= 0.0 || (zoom - 1.0).abs() < 1e-6 {
        return offsets_cached(sizes);
    }
    use std::cell::RefCell;
    use std::sync::Arc;
    const KEPT: usize = 8;
    const MIN_LEN: usize = 64;
    let zoom_key = (zoom * 10_000.0).round() as u32;
    ibis_tls::thread_local! {
        static ZOOM_CACHE: RefCell<Vec<(u32, Vec<Emu>, Arc<[Emu]>)>> = const { RefCell::new(Vec::new()) };
    }
    if sizes.len() < MIN_LEN {
        return zoomed_offsets(sizes, zoom).into();
    }
    ZOOM_CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(i) = cache.iter().position(|(zk, kept, _)| *zk == zoom_key && kept.as_slice() == sizes) {
            let hit = cache.remove(i);
            let offs = hit.2.clone();
            cache.insert(0, hit);
            return offs;
        }
        let made: Arc<[Emu]> = zoomed_offsets(sizes, zoom).into();
        cache.insert(0, (zoom_key, sizes.to_vec(), made.clone()));
        cache.truncate(KEPT);
        made
    })
}

fn zoomed_offset_at(sizes: &[Emu], default: Emu, index: usize, zoom: f64) -> Emu {
    let listed: Emu = sizes.iter().take(index).fold(0, |at: Emu, &s| at.saturating_add(screen_zoomed_step(s, zoom)));
    let extra = index.saturating_sub(sizes.len()) as Emu;
    listed.saturating_add(extra.saturating_mul(screen_zoomed_step(default, zoom)))
}

/// Map a 100%-zoom EMU coordinate `v` along a sheet's axis to zoom-normalized EMU,
/// preserving the cell index and unscaled within-cell offset (clamped to the zoomed cell extent).
pub fn remap_axis_to_zoom(
    v: Emu,
    origin: Emu,
    base_offsets: &[Emu],
    base_default: Emu,
    zoomed_offsets: &[Emu],
    zoomed_default: Emu,
) -> Emu {
    let rel = v - origin;
    if rel <= 0 {
        return origin + rel;
    }
    let last_idx = base_offsets.len().saturating_sub(1);
    let base_end = base_offsets.get(last_idx).copied().unwrap_or(0);
    let zoomed_end = zoomed_offsets.get(last_idx).copied().unwrap_or(0);
    if rel >= base_end {
        if base_default > 0 {
            let extra = rel - base_end;
            let whole = extra / base_default;
            let rem = (extra % base_default).clamp(0, zoomed_default.max(0));
            return origin + zoomed_end + whole * zoomed_default + rem;
        }
        return origin + zoomed_end + (rel - base_end);
    }
    let i = base_offsets.partition_point(|&o| o <= rel).saturating_sub(1).min(last_idx.saturating_sub(1));
    let cell_off = rel - base_offsets[i];
    let zoomed_cell_len = (zoomed_offsets[i + 1] - zoomed_offsets[i]).max(0);
    origin + zoomed_offsets[i] + cell_off.clamp(0, zoomed_cell_len)
}

/// A gradient fill of a cell (`gradientFill`).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CellGradient {
    Linear { degree: u16, stops: Vec<(u16, Rgb)> },
    Path { path: GradientPath, focus: [u32; 4], stops: Vec<(u16, Rgb)> },
}

/// The stops of a cell gradient in the order of their positions (the order a `gradientFill` is written and drawn in; a stable
/// sort, so stops at the same position keep their order).
pub fn sorted_stops(stops: &[(u16, Rgb)]) -> Vec<(u16, Rgb)> {
    let mut sorted = stops.to_vec();
    sorted.sort_by_key(|s| s.0);
    sorted
}

impl CellGradient {
    /// Convert to drawing [`Fill`] for gradient rendering.
    pub fn to_fill(&self) -> Fill {
        match self {
            Self::Linear { degree, stops } => {
                let angle = *degree as i32 * 60_000;
                let stops = sorted_stops(stops).into_iter().map(|(pos, col)| GradientStop {
                    position: pos as u32 * 100,
                    color: Color::opaque(col),
                }).collect();
                Fill::Linear { angle, scaled: false, stops }
            }
            Self::Path { path, focus, stops } => {
                let focus = focus.map(|v| v as i32);
                let stops = sorted_stops(stops).into_iter().map(|(pos, col)| GradientStop {
                    position: pos as u32 * 100,
                    color: Color::opaque(col),
                }).collect();
                Fill::Path { path: *path, focus, stops }
            }
        }
    }
}

/// A workbook's protection (`workbookProtection`): whether structure and/or
/// windows are locked, and password hash if protected with a password.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkbookProtection {
    /// `workbookAlgorithmName` (`SHA-512`), `workbookHashValue` and `workbookSaltValue` (Base64)
    /// and `workbookSpinCount`, as Excel writes them.
    pub hash: Option<PasswordHash>,
    /// Legacy 16-bit hash (`workbookPassword`, hex).
    pub legacy: Option<String>,
    /// Whether the workbook structure (sheets added, deleted, renamed,
    /// hidden, moved) is locked (`lockStructure`).
    pub lock_structure: bool,
    /// Whether the workbook windows are locked (`lockWindows`).
    pub lock_windows: bool,
    /// Whether revision tracking is locked (`lockRevision`).
    pub lock_revision: bool,
}

/// A sheet's protection (`sheetProtection`): its password, if any, as a
/// hash (never the password itself), and what may still be done.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SheetProtection {
    /// `algorithmName` (`SHA-512`), `hashValue` and `saltValue` (Base64)
    /// and `spinCount`, as Excel writes them.
    pub hash: Option<PasswordHash>,
    /// The old 16-bit hash (`password`, 4 hex digits) of older files.
    pub legacy: Option<String>,
    /// What may be done while protected: each is Excel's attribute (which
    /// says that it is *not* allowed when 1, except the two selections).
    pub allowed: ProtectionAllowed,
}

/// A protected range on a worksheet (`protectedRange` in `protectedRanges`).
/// Allows specific users or anyone with the password to edit the range even
/// when the sheet is protected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProtectedRange {
    /// Title / name of the range (e.g. "Range1").
    pub name: String,
    /// The cell ranges covered.
    pub ranges: Vec<CellRange>,
    /// Password hash (SHA-512, etc.), if password-protected.
    pub hash: Option<PasswordHash>,
    /// Legacy 16-bit password hash, if present.
    pub legacy: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordHash {
    pub algorithm: String,
    pub hash: String,
    pub salt: String,
    pub spin_count: u32,
}

/// The operations allowed on a protected sheet (Excel's check boxes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProtectionAllowed {
    pub select_locked: bool,
    pub select_unlocked: bool,
    pub format_cells: bool,
    pub format_columns: bool,
    pub format_rows: bool,
    pub insert_columns: bool,
    pub insert_rows: bool,
    pub insert_hyperlinks: bool,
    pub delete_columns: bool,
    pub delete_rows: bool,
    pub sort: bool,
    pub auto_filter: bool,
    pub pivot_tables: bool,
    pub objects: bool,
    pub scenarios: bool,
}

impl Default for ProtectionAllowed {
    /// Excel's default: selecting cells only.
    fn default() -> Self {
        Self {
            select_locked: true,
            select_unlocked: true,
            format_cells: false,
            format_columns: false,
            format_rows: false,
            insert_columns: false,
            insert_rows: false,
            insert_hyperlinks: false,
            delete_columns: false,
            delete_rows: false,
            sort: false,
            auto_filter: false,
            pivot_tables: false,
            objects: false,
            scenarios: false,
        }
    }
}

#[cfg(test)]
mod size_tests {
    /// A million-row CSV is 21 million cells: every byte of a cell is 21 MB of memory.
    #[test]
    fn a_cell_stays_small() {
        assert!(std::mem::size_of::<super::SheetCell>() <= 112, "SheetCell is {} bytes", std::mem::size_of::<super::SheetCell>());
    }

    /// Issue #203: the offsets of a sheet of many rows are made once, not for every call (a frame asks many times): the same vector comes back until a height changes, and then the new offsets.
    #[test]
    fn the_offsets_of_many_rows_are_kept_until_a_height_changes() {
        let mut rows: Vec<super::Emu> = vec![254_000; 100_000];
        let first = super::offsets_cached(&rows);
        let again = super::offsets_cached(&rows);
        assert!(std::sync::Arc::ptr_eq(&first, &again), "the same offsets, not made again");
        assert_eq!(first.len(), rows.len() + 1);
        assert_eq!(first[rows.len()], 254_000 * 100_000);
        rows[10] = 0;
        let changed = super::offsets_cached(&rows);
        assert!(!std::sync::Arc::ptr_eq(&first, &changed), "a changed height gives new offsets");
        assert_eq!(changed[11], 254_000 * 10);
        assert_eq!(super::offset_at(&rows, 11), changed[11]);
        // A short list is made each time, and right.
        assert_eq!(&*super::offsets_cached(&[3, 4]), &[0, 3, 7]);
    }
}

#[cfg(test)]
#[path = "tests/letter_on_a4.rs"]
mod letter_on_a4_tests;
