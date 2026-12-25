// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Bridge between `WorkbookSnapshot` (inside `ibis-vba-runtime`) and `ibis-calc` for formula
//! recalculation, dynamic array spills, `Application.Evaluate`, and `WorksheetFunction`.

use std::collections::HashMap;

use ibis_calc::eval::{Book, Ctx, Stored, Value as CalcValue};
use ibis_calc::formula::parse as parse_formula;
use ibis_calc::value::{CellError, CellValue};
use ibis_vba::{HostError, Value, VbaArray};

use crate::protocol::{CellSnapshot, CellValJson, SheetSnapshot, WorkbookSnapshot};

/// Parse a 1-based Excel column letters string (`"A"` -> `0`, `"Z"` -> `25`, `"AA"` -> `26`).
pub(crate) fn parse_col_letters(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 3 {
        return None;
    }
    let mut col: u32 = 0;
    for b in s.bytes() {
        if !b.is_ascii_alphabetic() {
            return None;
        }
        col = col * 26 + (b.to_ascii_uppercase() - b'A') as u32 + 1;
    }
    col.checked_sub(1)
}

/// Format a 0-based column index to Excel column letters (`0` -> `"A"`, `26` -> `"AA"`).
pub(crate) fn format_col_letters(col: u32) -> String {
    let mut n = col + 1;
    let mut chars = Vec::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        chars.push((b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    chars.reverse();
    chars.into_iter().collect()
}

/// Format a 0-based `(row, col)` as `$A$1` or `A1`.
pub(crate) fn format_a1(row: u32, col: u32, abs_row: bool, abs_col: bool) -> String {
    let mut out = String::new();
    if abs_col {
        out.push('$');
    }
    out.push_str(&format_col_letters(col));
    if abs_row {
        out.push('$');
    }
    out.push_str(&(row + 1).to_string());
    out
}

/// Parse an A1 single cell reference (`"A1"`, `"$B$12"`) into 0-based `(row, col)`.
pub(crate) fn parse_a1_cell(s: &str) -> Option<(u32, u32)> {
    let s = s.trim();
    let bytes = s.as_bytes();
    let mut i = 0;
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    let col = parse_col_letters(&s[col_start..i])?;
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let row_str = &s[i..];
    if row_str.is_empty() || !row_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let row_1: u32 = row_str.parse().ok()?;
    let row = row_1.checked_sub(1)?;
    if row >= 1_048_576 || col >= 16_384 {
        return None;
    }
    Some((row, col))
}

/// Parsed A1 range reference (possibly prefixed with `SheetName!` or ending in `#` spill operator).
#[derive(Clone, Debug)]
pub(crate) struct ParsedA1Range {
    pub(crate) sheet_name: Option<String>,
    pub(crate) r1: u32,
    pub(crate) c1: u32,
    pub(crate) r2: u32,
    pub(crate) c2: u32,
    pub(crate) spill: bool,
}

/// Parse an A1 range string like `"A1:C5"`, `"Sheet2!B2"`, `"'Sales Data'!A1:B3"`, `"D1#"`,
/// `"2:4"`, or `"B:D"`.
pub(crate) fn parse_a1_range(raw: &str) -> Option<ParsedA1Range> {
    let mut s = raw.trim();
    if let Some(stripped) = s.strip_prefix('=') {
        s = stripped.trim();
    }
    let (sheet_name, addr) = if let Some(bang) = s.rfind('!') {
        let mut sh = s[..bang].trim();
        if sh.starts_with('\'') && sh.ends_with('\'') && sh.len() >= 2 {
            sh = &sh[1..sh.len() - 1];
        }
        (Some(sh.replace("''", "'")), s[bang + 1..].trim())
    } else {
        (None, s)
    };

    let (addr, spill) = if let Some(stripped) = addr.strip_suffix('#') {
        (stripped.trim(), true)
    } else {
        (addr, false)
    };

    if let Some((left, right)) = addr.split_once(':') {
        if let (Some((r1, c1)), Some((r2, c2))) = (parse_a1_cell(left), parse_a1_cell(right)) {
            return Some(ParsedA1Range {
                sheet_name,
                r1: r1.min(r2),
                c1: c1.min(c2),
                r2: r1.max(r2),
                c2: c1.max(c2),
                spill,
            });
        }
        // Whole rows `"2:5"`
        let l = left.trim().trim_start_matches('$');
        let r = right.trim().trim_start_matches('$');
        if !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()) && !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()) {
            let r1 = l.parse::<u32>().ok()?.checked_sub(1)?;
            let r2 = r.parse::<u32>().ok()?.checked_sub(1)?;
            return Some(ParsedA1Range {
                sheet_name,
                r1: r1.min(r2),
                c1: 0,
                r2: r1.max(r2),
                c2: 16_383,
                spill: false,
            });
        }
        // Whole columns `"B:D"`
        if let (Some(c1), Some(c2)) = (parse_col_letters(l), parse_col_letters(r)) {
            return Some(ParsedA1Range {
                sheet_name,
                r1: 0,
                c1: c1.min(c2),
                r2: 1_048_575,
                c2: c1.max(c2),
                spill: false,
            });
        }
        return None;
    }

    let (r, c) = parse_a1_cell(addr)?;
    Some(ParsedA1Range {
        sheet_name,
        r1: r,
        c1: c,
        r2: r,
        c2: c,
        spill,
    })
}

/// Convert [`CellValJson`] to `ibis_calc::CellValue`.
pub(crate) fn json_to_calc(v: &CellValJson) -> CellValue {
    match v {
        CellValJson::Empty => CellValue::Empty,
        CellValJson::Number(n) => CellValue::Number(*n),
        CellValJson::Text(s) => CellValue::Text(s.clone()),
        CellValJson::Bool(b) => CellValue::Bool(*b),
        CellValJson::Error(e) => CellValue::Error(parse_cell_error(e)),
    }
}

/// Convert `ibis_calc::CellValue` to [`CellValJson`].
pub(crate) fn calc_to_json(v: &CellValue) -> CellValJson {
    match v {
        CellValue::Empty => CellValJson::Empty,
        CellValue::Number(n) => CellValJson::Number(*n),
        CellValue::Text(s) => CellValJson::Text(s.clone()),
        CellValue::Bool(b) => CellValJson::Bool(*b),
        CellValue::Error(e) => CellValJson::Error(cell_error_text(*e).to_owned()),
    }
}

/// Convert [`CellValJson`] to `ibis_vba::Value`.
pub(crate) fn json_to_vba(v: &CellValJson) -> Value {
    match v {
        CellValJson::Empty => Value::Empty,
        CellValJson::Number(n) => Value::Double(*n),
        CellValJson::Text(s) => Value::Text(s.clone()),
        CellValJson::Bool(b) => Value::Boolean(*b),
        CellValJson::Error(e) => Value::Error(excel_error_code(e)),
    }
}

/// Convert `ibis_vba::Value` to [`CellValJson`].
pub(crate) fn vba_to_json(v: &Value) -> CellValJson {
    match v {
        Value::Empty | Value::Null | Value::Missing => CellValJson::Empty,
        Value::Boolean(b) => CellValJson::Bool(*b),
        Value::Byte(n) => CellValJson::Number(f64::from(*n)),
        Value::Integer(n) => CellValJson::Number(f64::from(*n)),
        Value::Long(n) => CellValJson::Number(f64::from(*n)),
        Value::LongLong(n) => CellValJson::Number(*n as f64),
        Value::Single(n) => CellValJson::Number(f64::from(*n)),
        Value::Double(n) => CellValJson::Number(*n),
        Value::Currency(n) => CellValJson::Number(*n as f64 / 10_000.0),
        Value::Date(d) => CellValJson::Number(*d),
        Value::Decimal(_) => {
            let text = v.text();
            text.parse::<f64>()
                .map(CellValJson::Number)
                .unwrap_or(CellValJson::Text(text))
        }
        Value::Text(s) => CellValJson::Text(s.clone()),
        Value::Error(code) => CellValJson::Error(code_to_error_text(*code).to_owned()),
        other => CellValJson::Text(other.text()),
    }
}

pub(crate) fn parse_cell_error(s: &str) -> CellError {
    match s.trim() {
        "#NULL!" => CellError::Null,
        "#DIV/0!" => CellError::Div0,
        "#VALUE!" => CellError::Value,
        "#REF!" => CellError::Ref,
        "#NAME?" => CellError::Name,
        "#NUM!" => CellError::Num,
        "#N/A" => CellError::NA,
        "#SPILL!" => CellError::Spill,
        "#CALC!" => CellError::Calc,
        _ => CellError::Value,
    }
}

pub(crate) fn cell_error_text(e: CellError) -> &'static str {
    match e {
        CellError::Null => "#NULL!",
        CellError::Div0 => "#DIV/0!",
        CellError::Value => "#VALUE!",
        CellError::Ref => "#REF!",
        CellError::Name => "#NAME?",
        CellError::Num => "#NUM!",
        CellError::NA => "#N/A",
        CellError::Spill => "#SPILL!",
        CellError::Calc => "#CALC!",
        CellError::GettingData => "#GETTING_DATA",
        CellError::Field => "#FIELD!",
        CellError::Connect => "#CONNECT!",
        CellError::Blocked => "#BLOCKED!",
        CellError::Unknown => "#UNKNOWN!",
        CellError::Busy | CellError::External | CellError::Python => "#VALUE!",
    }
}

fn excel_error_code(e: &str) -> u16 {
    match e.trim() {
        "#NULL!" => 2000,
        "#DIV/0!" => 2007,
        "#VALUE!" => 2015,
        "#REF!" => 2023,
        "#NAME?" => 2029,
        "#NUM!" => 2036,
        "#N/A" => 2042,
        _ => 2015,
    }
}

fn code_to_error_text(code: u16) -> &'static str {
    match code {
        2000 => "#NULL!",
        2007 => "#DIV/0!",
        2015 => "#VALUE!",
        2023 => "#REF!",
        2029 => "#NAME?",
        2036 => "#NUM!",
        2042 => "#N/A",
        _ => "#VALUE!",
    }
}

/// Lightweight `ibis_calc::eval::Book` view backed by a [`WorkbookSnapshot`].
pub(crate) struct SnapshotBook<'a> {
    pub(crate) wb: &'a WorkbookSnapshot,
    index: Vec<HashMap<(u32, u32), usize>>,
}

impl<'a> SnapshotBook<'a> {
    pub(crate) fn new(wb: &'a WorkbookSnapshot) -> Self {
        let index = wb
            .sheets
            .iter()
            .map(|sh| {
                sh.cells
                    .iter()
                    .enumerate()
                    .map(|(i, c)| ((c.row, c.col), i))
                    .collect()
            })
            .collect();
        Self { wb, index }
    }

    fn cell(&self, sheet: usize, row: u32, col: u32) -> Option<&'a CellSnapshot> {
        let i = *self.index.get(sheet)?.get(&(row, col))?;
        self.wb.sheets.get(sheet)?.cells.get(i)
    }
}

impl Book for SnapshotBook<'_> {
    fn sheet_count(&self) -> usize {
        self.wb.sheets.len()
    }

    fn sheet_name(&self, sheet: usize) -> &str {
        // (A sheet that was not read is not found: its cells are not empty ones.)
        self.wb
            .sheets
            .get(sheet)
            .filter(|s| !s.unread)
            .map(|s| s.name.as_str())
            .unwrap_or("")
    }

    fn value(&self, sheet: usize, row: u32, column: u32) -> CellValue {
        self.cell(sheet, row, column)
            .map(|c| json_to_calc(&c.value))
            .unwrap_or(CellValue::Empty)
    }

    fn formula(&self, sheet: usize, row: u32, column: u32) -> Option<&str> {
        self.cell(sheet, row, column)
            .and_then(|c| c.formula.as_deref())
            .map(|f| f.strip_prefix('=').unwrap_or(f))
    }

    fn for_each_cell(
        &self,
        sheet: usize,
        area: (u32, u32, u32, u32),
        f: &mut dyn FnMut(u32, u32, &CellValue),
    ) {
        let Some(sh) = self.wb.sheets.get(sheet) else {
            return;
        };
        let (r1, c1, r2, c2) = area;
        for c in &sh.cells {
            if c.row >= r1 && c.row <= r2 && c.col >= c1 && c.col <= c2 {
                let cv = json_to_calc(&c.value);
                f(c.row, c.col, &cv);
            }
        }
    }

    fn extent(&self, sheet: usize) -> (u32, u32) {
        let Some(sh) = self.wb.sheets.get(sheet) else {
            return (0, 0);
        };
        let mut max_r = 0u32;
        let mut max_c = 0u32;
        let mut any = false;
        for c in &sh.cells {
            if !matches!(c.value, CellValJson::Empty) || c.formula.is_some() {
                max_r = max_r.max(c.row);
                max_c = max_c.max(c.col);
                any = true;
            }
        }
        if any { (max_r + 1, max_c + 1) } else { (0, 0) }
    }

    fn defined_name(&self, name: &str, sheet: Option<usize>) -> Option<String> {
        if let Some(si) = sheet {
            let sh_name = self.sheet_name(si);
            if let Some(dn) = self.wb.defined_names.iter().find(|d| {
                d.name.eq_ignore_ascii_case(name)
                    && d.scope_sheet
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case(sh_name))
            }) {
                return Some(dn.refers_to.strip_prefix('=').unwrap_or(&dn.refers_to).to_owned());
            }
        }
        self.wb
            .defined_names
            .iter()
            .find(|d| d.name.eq_ignore_ascii_case(name) && d.scope_sheet.is_none())
            .map(|d| d.refers_to.strip_prefix('=').unwrap_or(&d.refers_to).to_owned())
    }

    fn dynamic(&self, sheet: usize, row: u32, column: u32) -> bool {
        self.cell(sheet, row, column)
            .is_some_and(|c| c.dynamic_array)
    }

    fn spill_area(&self, sheet: usize, row: u32, column: u32) -> Option<(u32, u32, u32, u32)> {
        let (rows, cols) = self.cell(sheet, row, column)?.spill_size?;
        Some((
            row,
            column,
            row + rows.saturating_sub(1),
            column + cols.saturating_sub(1),
        ))
    }

    fn row_hidden(&self, sheet: usize, row: u32) -> bool {
        self.wb
            .sheets
            .get(sheet)
            .is_some_and(|s| s.hidden_rows.contains(&row))
    }

    fn date1904(&self) -> bool {
        false
    }
}

pub(crate) type FormulaEvalResult = (CellValue, Option<(u32, u32, Vec<CellValue>)>);

/// Evaluate a formula string (with or without leading `=`) in `wb` at `(sheet, row, col)` and
/// return either a scalar `CellValue` or a 2D array `(rows, cols, values)` for dynamic arrays.
pub(crate) fn eval_formula_in_workbook(
    wb: &WorkbookSnapshot,
    sheet: usize,
    row: u32,
    col: u32,
    formula: &str,
    as_dynamic_array: bool,
) -> Result<FormulaEvalResult, String> {
    let body = formula.strip_prefix('=').unwrap_or(formula).trim();
    let expr = parse_formula(body).map_err(|e| format!("formula parse error: {e}"))?;
    let book = SnapshotBook::new(wb);
    let mut ctx = Ctx::new(&book, &Stored, sheet, row, col);
    ctx.in_array_context = as_dynamic_array;
    let raw = ctx.eval(&expr);
    match raw {
        CalcValue::Array(arr) => {
            let rows = arr.rows as u32;
            let cols = arr.columns as u32;
            let flat: Vec<CellValue> = arr
                .data
                .iter()
                .map(|v| calc_value_to_cell(v, &book, 0))
                .collect();
            let top_left = flat.first().cloned().unwrap_or(CellValue::Empty);
            if rows > 1 || cols > 1 || as_dynamic_array {
                Ok((top_left, Some((rows, cols, flat))))
            } else {
                Ok((top_left, None))
            }
        }
        other => Ok((calc_value_to_cell(&other, &book, 0), None)),
    }
}

const MAX_CALC_DEPTH: usize = 8;

fn calc_value_to_cell(v: &CalcValue, book: &dyn Book, depth: usize) -> CellValue {
    if depth >= MAX_CALC_DEPTH {
        return CellValue::Error(CellError::Value);
    }
    match v {
        CalcValue::Empty | CalcValue::Omitted => CellValue::Empty,
        CalcValue::Number(n) => CellValue::Number(*n),
        CalcValue::Text(s) => CellValue::Text(s.clone()),
        CalcValue::Bool(b) => CellValue::Bool(*b),
        CalcValue::Error(e) => CellValue::Error(*e),
        CalcValue::Array(arr) => arr
            .data
            .first()
            .map(|first| calc_value_to_cell(first, book, depth + 1))
            .unwrap_or(CellValue::Empty),
        CalcValue::Ref(areas) => areas
            .first()
            .map(|a| book.value(a.sheet, a.first_row, a.first_column))
            .unwrap_or(CellValue::Error(CellError::Ref)),
        CalcValue::Lambda(_) => CellValue::Error(CellError::Calc),
    }
}

/// Recalculate all formulas in `wb` in a bounded multi-pass topological sweep (up to 4 passes for
/// chained formulas), updating cell values and dynamic array spill cells in-place.
pub(crate) fn recalculate_workbook(wb: &mut WorkbookSnapshot, only_sheet: Option<usize>) {
    for _pass in 0..4 {
        let mut changed = false;
        let sheet_indices: Vec<usize> = match only_sheet {
            Some(s) if s < wb.sheets.len() => vec![s],
            _ => (0..wb.sheets.len()).collect(),
        };
        for si in sheet_indices {
            // Collect formula cells on this sheet.
            let formulas: Vec<(u32, u32, String, bool, bool)> = wb.sheets[si]
                .cells
                .iter()
                .filter_map(|c| {
                    let f = c.formula.as_ref()?;
                    Some((c.row, c.col, f.clone(), c.array_formula, c.dynamic_array))
                })
                .collect();

            for (r, c, formula, is_arr, is_dyn) in formulas {
                let want_array = is_arr || is_dyn || looks_like_dynamic_array_formula(&formula);
                let Ok((scalar, spill)) =
                    eval_formula_in_workbook(wb, si, r, c, &formula, want_array)
                else {
                    continue;
                };
                let new_val = calc_to_json(&scalar);
                let sh = &mut wb.sheets[si];
                let prev_spill = find_cell_mut(sh, r, c).and_then(|cell| cell.spill_size);
                if let Some(cell) = find_cell_mut(sh, r, c) {
                    if cell.value != new_val {
                        cell.value = new_val;
                        changed = true;
                    }
                    if let Some((sr, sc, ref vals)) = spill {
                        if sr > 1 || sc > 1 {
                            cell.spill_size = Some((sr, sc));
                            cell.dynamic_array = true;
                            // Clear any previous spill cells outside the new footprint.
                            if let Some((pr, pc)) = prev_spill {
                                for dr in 0..pr {
                                    for dc in 0..pc {
                                        if (dr > 0 || dc > 0) && (dr >= sr || dc >= sc)
                                            && let Some(old) = find_cell_mut(sh, r + dr, c + dc)
                                                && old.formula.is_none() {
                                                    old.value = CellValJson::Empty;
                                                }
                                    }
                                }
                            }
                            for dr in 0..sr {
                                for dc in 0..sc {
                                    if dr == 0 && dc == 0 {
                                        continue;
                                    }
                                    let idx = (dr * sc + dc) as usize;
                                    let sv = vals
                                        .get(idx)
                                        .map(calc_to_json)
                                        .unwrap_or(CellValJson::Empty);
                                    let target = get_or_insert_cell_mut(sh, r + dr, c + dc);
                                    if target.formula.is_none() && target.value != sv {
                                        target.value = sv;
                                        changed = true;
                                    }
                                }
                            }
                        } else {
                            cell.spill_size = None;
                        }
                    } else {
                        cell.spill_size = None;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
}

fn looks_like_dynamic_array_formula(formula: &str) -> bool {
    let upper = formula.to_ascii_uppercase();
    [
        "SEQUENCE(",
        "SORT(",
        "SORTBY(",
        "UNIQUE(",
        "FILTER(",
        "TRANSPOSE(",
        "VSTACK(",
        "HSTACK(",
        "TOCOL(",
        "TOROW(",
        "TAKE(",
        "DROP(",
        "EXPAND(",
        "CHOOSECOLS(",
        "CHOOSEROWS(",
        "WRAPROWS(",
        "WRAPCOLS(",
    ]
    .iter()
    .any(|kw| upper.contains(kw))
}

pub(crate) fn find_cell_mut(sh: &mut SheetSnapshot, row: u32, col: u32) -> Option<&mut CellSnapshot> {
    sh.cells.iter_mut().find(|c| c.row == row && c.col == col)
}

pub(crate) fn get_or_insert_cell_mut(sh: &mut SheetSnapshot, row: u32, col: u32) -> &mut CellSnapshot {
    if let Some(pos) = sh.cells.iter().position(|c| c.row == row && c.col == col) {
        return &mut sh.cells[pos];
    }
    sh.cells.push(CellSnapshot {
        row,
        col,
        locked: true,
        ..CellSnapshot::default()
    });
    sh.cells.last_mut().expect("just pushed")
}

const MAX_VBA_ARRAY_CELLS: usize = 65_536;

/// Convert a `ibis_calc::eval::Value` into a VBA `Value` (returning a 1-based 2D `VbaArray` for
/// multi-cell array results from `WorksheetFunction` / `Evaluate`).
pub(crate) fn calc_result_to_vba(
    wb: &WorkbookSnapshot,
    sheet: usize,
    row: u32,
    col: u32,
    formula: &str,
) -> Result<Value, HostError> {
    let body = formula.strip_prefix('=').unwrap_or(formula).trim();
    let expr = parse_formula(body)
        .map_err(|e| HostError::new(1004, format!("Unable to evaluate formula '{body}': {e}")))?;
    let book = SnapshotBook::new(wb);
    let mut ctx = Ctx::new(&book, &Stored, sheet, row, col);
    ctx.in_array_context = true;
    let raw = ctx.eval(&expr);
    match raw {
        CalcValue::Array(arr) => {
            if arr.rows == 1 && arr.columns == 1 {
                let cv = arr
                    .data
                    .first()
                    .map(|v| calc_value_to_cell(v, &book, 0))
                    .unwrap_or(CellValue::Empty);
                return Ok(json_to_vba(&calc_to_json(&cv)));
            }
            let total = arr.rows.saturating_mul(arr.columns);
            if total > MAX_VBA_ARRAY_CELLS {
                return Err(HostError::new(7, "Formula array result exceeds VBA array limit"));
            }
            let mut elements = Vec::with_capacity(total.min(MAX_VBA_ARRAY_CELLS));
            for r in 0..arr.rows {
                for c in 0..arr.columns {
                    let cv = calc_value_to_cell(arr.get(r, c), &book, 0);
                    elements.push(json_to_vba(&calc_to_json(&cv)));
                }
            }
            let vba_arr = VbaArray::matrix(arr.rows as i32, arr.columns as i32, elements)
                .ok_or_else(|| HostError::new(1004, "Array result exceeds VBA bounds"))?;
            Ok(Value::Array(Box::new(vba_arr)))
        }
        other => {
            let cv = calc_value_to_cell(&other, &book, 0);
            if let CellValue::Error(err) = cv {
                return Ok(Value::Error(excel_error_code(cell_error_text(err))));
            }
            Ok(json_to_vba(&calc_to_json(&cv)))
        }
    }
}

const MAX_ARG_FORMAT_DEPTH: usize = 4;

/// Format a VBA argument into an Excel formula argument literal (used for `WorksheetFunction.*`).
pub(crate) fn format_vba_arg_as_formula(
    v: &Value,
    range_formatter: &dyn Fn(ibis_vba::ObjectHandle) -> Option<String>,
) -> Result<String, HostError> {
    format_vba_arg_depth(v, range_formatter, 0)
}

fn format_vba_arg_depth(
    v: &Value,
    range_formatter: &dyn Fn(ibis_vba::ObjectHandle) -> Option<String>,
    depth: usize,
) -> Result<String, HostError> {
    if depth >= MAX_ARG_FORMAT_DEPTH {
        return Err(HostError::new(1004, "WorksheetFunction array nesting limit exceeded"));
    }
    match v {
        Value::Object(h) => {
            if let Some(addr) = range_formatter(*h) {
                Ok(addr)
            } else {
                Err(HostError::new(1004, "Unsupported object argument to WorksheetFunction"))
            }
        }
        Value::Empty | Value::Missing => Ok(String::new()),
        Value::Boolean(b) => Ok(if *b { "TRUE".to_owned() } else { "FALSE".to_owned() }),
        Value::Byte(n) => Ok(n.to_string()),
        Value::Integer(n) => Ok(n.to_string()),
        Value::Long(n) => Ok(n.to_string()),
        Value::LongLong(n) => Ok(n.to_string()),
        Value::Single(n) => Ok(n.to_string()),
        Value::Double(n) => Ok(n.to_string()),
        Value::Currency(n) => Ok(format!("{}", *n as f64 / 10_000.0)),
        Value::Date(d) => Ok(d.to_string()),
        Value::Decimal(_) => Ok(v.text()),
        Value::Text(s) => Ok(format!("\"{}\"", s.replace('"', "\"\""))),
        Value::Array(arr) => {
            // Convert 1D/2D VBA array into an Excel array constant `{a,b;c,d}`.
            let bounds = arr.bounds();
            if bounds.is_empty() {
                return Ok("{}".to_owned());
            }
            let (r_lo, r_hi, c_lo, c_hi, is_1d) = if bounds.len() == 1 {
                (0, 0, bounds[0].0, bounds[0].1, true)
            } else {
                (bounds[0].0, bounds[0].1, bounds[1].0, bounds[1].1, false)
            };
            let mut out = String::from("{");
            for r in r_lo..=r_hi {
                if r > r_lo {
                    out.push(';');
                }
                for c in c_lo..=c_hi {
                    if c > c_lo {
                        out.push(',');
                    }
                    let elem = if is_1d {
                        arr.value_at(&[c]).unwrap_or(Value::Empty)
                    } else {
                        arr.value_at(&[r, c]).unwrap_or(Value::Empty)
                    };
                    out.push_str(&format_vba_arg_depth(&elem, range_formatter, depth + 1)?);
                }
            }
            out.push('}');
            Ok(out)
        }
        other => Ok(format!("\"{}\"", other.text().replace('"', "\"\""))),
    }
}
