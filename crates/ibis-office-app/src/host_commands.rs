// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0295: Web/host command bridge (`IbisOfficeHandle` command catalog, `runCommand`,
//! high-level document operations, and macro-free byte export).
//!
//! Single source of truth: every command name, description, JSON Schema, `readOnly`,
//! `returnsContent`, and execution path derives directly from `ibis_doc_service::catalog()`
//! and `ibis_doc_service::LiveHost` over the live editor (`crate::live_windows::AppWindows`).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::App;
use ibis_doc_model::{
    Block, CellValue, Command, EMU_PER_POINT, EmuRect, EmuSize, FlowPos, MediaFormat,
    Picture, Shape, ShapeKind,
};
use ibis_doc_service::categories::{
    category_of, tool_takes_path, validate_args_against_schema, web_host_categories, web_host_tools,
};
use ibis_doc_service::{Access, Limits, LiveHost, LivePolicy, ToolError};
use ibis_formats::{Kind, document_types};
use serde_json::{Map, Value, json};

const EMU_PER_96DPI_PIXEL: f64 = 9_525.0; // 914_400 / 96

ibis_tls::thread_local! {
    static HOST: RefCell<Option<LiveHost>> = const { RefCell::new(None) };
}

fn ok_json(value: Value) -> Value {
    json!({ "ok": true, "value": value })
}

fn err_json(code: &str, message: impl Into<String>) -> Value {
    json!({ "ok": false, "error": { "code": code, "message": message.into() } })
}

fn err_from_tool(e: ToolError) -> Value {
    err_json(e.code, e.message)
}

fn read_only_err() -> Value {
    err_json("readOnly", ibis_office_shell::i18n::text("shell.host.read-only").to_string())
}

fn editor_is_read_only(cx: &mut App) -> bool {
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
        editor.host.read_only.is_some() || editor.read_only
    })
    .unwrap_or(false)
}

fn active_doc_info(cx: &mut App) -> Option<(String, Kind)> {
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
        if !editor.has_document {
            return None;
        }
        let id = ibis_office_shell::tab_document::format_document_id(editor.active_document_id());
        Some((id, editor.kind()))
    })
    .flatten()
}

/// R03 / R29: list the 10 catalog categories with their Web-available tool counts.
pub(crate) fn list_command_categories_json() -> String {
    let list: Vec<Value> = web_host_categories()
        .into_iter()
        .map(|(c, count)| {
            json!({
                "id": c.id,
                "title": c.title,
                "description": c.description,
                "count": count,
            })
        })
        .collect();
    Value::Array(list).to_string()
}

/// R01 / R02 / R03 / R29: list Web-available tools (excluding path-taking tools),
/// optionally filtered to a single category id.
pub(crate) fn list_commands_json(category: Option<&str>) -> String {
    let tools: Vec<Value> = web_host_tools()
        .into_iter()
        .filter(|t| match category {
            None => true,
            Some(cat) => category_of(t.name) == Some(cat),
        })
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.description,
                "inputSchema": (t.schema)(),
                "readOnly": t.access == Access::Read,
                "returnsContent": t.returns_content,
            })
        })
        .collect();
    Value::Array(tools).to_string()
}

/// R04 / R05 / R31: execute one catalog tool by name against the live editor window.
pub(crate) fn run_command(cx: &mut App, name: &str, args: &Value) -> Value {
    let Some(tool) = ibis_doc_service::catalog().iter().find(|t| t.name == name) else {
        return err_json("unknown_tool", format!("unknown tool: {name}"));
    };
    if tool_takes_path(tool) {
        return err_json(
            "unsupported_operation",
            format!("{name} requires a local file path and is not available in the browser"),
        );
    }
    if editor_is_read_only(cx) && tool.access != Access::Read {
        return read_only_err();
    }
    if let Err(e) = validate_args_against_schema(tool, args) {
        return err_from_tool(e);
    }
    HOST.with(|slot| {
        let mut guard = slot.borrow_mut();
        let host = guard.get_or_insert_with(|| LiveHost::new(env!("CARGO_PKG_VERSION"), None));
        let policy = LivePolicy { allow_dirs: Vec::new(), read_only: false, limits: Limits::default() };
        match host.call(&mut crate::live_windows::AppWindows(cx), policy, name, args) {
            Ok(value) => ok_json(value),
            Err(error) => err_from_tool(error),
        }
    })
}

pub(crate) fn run_command_json(cx: &mut App, name: &str, args_json: &str) -> String {
    let args: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return err_json("invalid_argument", format!("invalid JSON arguments: {e}")).to_string(),
    };
    run_command(cx, name, &args).to_string()
}

/// The kind of the document screens (not PDF, not a drawing) a host names, by its own extension in small letters.
fn ooxml_kind(name: &str) -> Option<Kind> {
    Kind::from_own_extension(name).filter(|k| k.own_extension() == name && document_types::is_editable_core_extension(name))
}

/// R08: create a blank `docx`, `xlsx`, or `pptx` document in the editor.
pub(crate) fn new_document(cx: &mut App, kind: &str, name: Option<String>) -> Result<(), String> {
    let doc_kind = ooxml_kind(kind).ok_or_else(|| format!("unsupported document kind: {kind}"))?;
    let default_stem = match doc_kind {
        Kind::Workbook => "workbook",
        Kind::Presentation => "presentation",
        _ => "document",
    };
    let opened = ibis_office_shell::file_actions::new_opened(doc_kind)?;
    let suffix = format!(".{kind}");
    let trimmed = name.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let file_name = match trimmed {
        Some(n) if n.to_ascii_lowercase().ends_with(&suffix) => n.to_string(),
        Some(n) => format!("{n}{suffix}"),
        None => format!("{default_stem}{suffix}"),
    };
    let applied = ibis_office_shell::host_editor::with_editor(cx, |editor, window, cx| {
        editor.commit_edit(window, cx);
        editor.apply_opened(file_name.into(), opened, None, window, cx);
        editor.host.binding = None;
        editor.host.read_only = None;
        editor.host.last_dirty = false;
        editor.sync_open_documents_now(window, cx);
        cx.notify();
    });
    if applied.is_none() {
        return Err("the editor is not running".to_string());
    }
    Ok(())
}

/// R09 / R30: open `.csv`, `.tsv`, `.xlsx`, `.xlsm`, `.docx`, `.pptx`, or `.pdf` from raw bytes
/// without disturbing the currently open document if parsing fails.
pub(crate) fn open_bytes(cx: &mut App, name: String, bytes: Vec<u8>) -> Result<(), String> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let opened = match ext.as_str() {
        ext if document_types::matches_subset(ext, document_types::PickerSubset::HostBytes) => {
            // Unified single open path: CSV/TSV uses `ibis_formats::csv::decode` (UTF-8 BOM / UTF-8 / Shift_JIS CP932, R30)
            // and direct in-memory table construction with Excel-compatible number/date typing (for programmatic analysis in
            // S02/S08/T22 without altering the interactive GUI's K0149 setting); OOXML strictly refuses malformed files (T23).
            ibis_calc::input::with_csv_excel_compat(true, || {
                ibis_office_shell::fixed_layout::open_any_strict(&name, bytes)
            })?
        }
        _ => return Err(format!("unsupported file extension: {name}")),
    };
    let applied = ibis_office_shell::host_editor::with_editor(cx, |editor, window, cx| {
        editor.commit_edit(window, cx);
        editor.apply_opened(name.into(), opened, None, window, cx);
        editor.host.binding = None;
        editor.host.read_only = None;
        editor.host.last_dirty = false;
        editor.sync_open_documents_now(window, cx);
        cx.notify();
    });
    if applied.is_none() {
        return Err("the editor is not running".to_string());
    }
    Ok(())
}

/// R10 / R31: set values / formulas on `sheet` at A1 `range` via `xlsx_set_cells`.
pub(crate) fn set_range_json(cx: &mut App, sheet: &str, range: &str, values_json: &str) -> String {
    if editor_is_read_only(cx) {
        return read_only_err().to_string();
    }
    let values: Value = match serde_json::from_str(values_json) {
        Ok(v) => v,
        Err(e) => return err_json("invalid_argument", format!("invalid values JSON: {e}")).to_string(),
    };
    let Some(rows) = values.as_array() else {
        return err_json("invalid_argument", "values must be a 2D array").to_string();
    };
    if !rows.iter().all(Value::is_array) {
        return err_json("invalid_argument", "values must be an array of row arrays").to_string();
    }
    let Some((doc_id, kind)) = active_doc_info(cx) else {
        return err_json("no_such_document", "no document is open").to_string();
    };
    if kind != Kind::Workbook {
        return err_json("unsupported_operation", "setRange requires a workbook").to_string();
    }
    let res = run_command(
        cx,
        "xlsx_set_cells",
        &json!({ "document_id": doc_id, "sheet": sheet, "range": range, "values": values }),
    );
    if res.get("ok").and_then(Value::as_bool) == Some(true) {
        // `xlsx_set_cells` already recalculates in Auto mode; force recalculation only if the workbook is in Manual mode.
        let manual = ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
            editor
                .presentation()
                .workbook
                .as_deref()
                .is_some_and(|w| w.calc_mode == ibis_doc_model::CalcMode::Manual)
        })
        .unwrap_or(false);
        if manual {
            let calc_res = run_command(cx, "xlsx_calculate_workbook", &json!({ "document_id": doc_id }));
            if calc_res.get("ok").and_then(Value::as_bool) != Some(true) {
                return calc_res.to_string();
            }
        }
    }
    res.to_string()
}

/// Parse an A1 cell or range (`A1`, `B2:D10`, `XFD1048576`) into 0-based `(r0, c0, r1, c1)`.
fn parse_a1_range(spec: &str) -> Result<(u32, u32, u32, u32), String> {
    const MAX_ROW: u32 = 1_048_576;
    const MAX_COL: u32 = 16_384;
    fn parse_cell(s: &str) -> Result<(u32, u32), String> {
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
        if i == col_start || i - col_start > 3 {
            return Err(format!("invalid cell reference: {s}"));
        }
        let mut col = 0u32;
        for &b in &bytes[col_start..i] {
            col = col * 26 + u32::from(b.to_ascii_uppercase() - b'A') + 1;
        }
        if col == 0 || col > MAX_COL {
            return Err(format!("column out of range: {s}"));
        }
        if bytes.get(i) == Some(&b'$') {
            i += 1;
        }
        let row_str = &s[i..];
        if row_str.is_empty() || !row_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(format!("invalid cell reference: {s}"));
        }
        let row: u32 = row_str.parse().map_err(|_| format!("row out of range: {s}"))?;
        if row == 0 || row > MAX_ROW {
            return Err(format!("row out of range: {s}"));
        }
        Ok((row - 1, col - 1))
    }
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("empty range".to_string());
    }
    if let Some((a, b)) = trimmed.split_once(':') {
        if a.is_empty() || b.is_empty() || b.contains(':') {
            return Err(format!("invalid range: {spec}"));
        }
        let (r0, c0) = parse_cell(a)?;
        let (r1, c1) = parse_cell(b)?;
        Ok((r0.min(r1), c0.min(c1), r0.max(r1), c0.max(c1)))
    } else {
        let (r, c) = parse_cell(trimmed)?;
        Ok((r, c, r, c))
    }
}

fn format_iso_date(serial: f64, date1904: bool) -> String {
    let whole = serial.floor();
    let (y, m, d) = ibis_calc::eval::convert::date_from_serial(whole as i64, date1904);
    let frac = serial - whole;
    if frac.abs() < 1e-6 {
        format!("{y:04}-{m:02}-{d:02}")
    } else {
        let total_secs = (frac * 86_400.0).round() as u32;
        let hh = (total_secs / 3600) % 24;
        let mm = (total_secs % 3600) / 60;
        let ss = total_secs % 60;
        format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}")
    }
}

fn format_plain_number(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_string();
    }
    let n = if n == 0.0 { 0.0 } else { n };
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{n:.0}")
    } else {
        let s = format!("{n}");
        s
    }
}

fn sanitize_tsv_cell(s: &str) -> String {
    // limit-ok: sized by in-memory cell string already stored in the workbook
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' | '\t' => out.push(' '),
            other => out.push(other),
        }
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RangeFormat {
    Value,
    Display,
}

fn parse_range_format(format: Option<&str>) -> Result<RangeFormat, String> {
    match format {
        None | Some("value") => Ok(RangeFormat::Value),
        Some("display") => Ok(RangeFormat::Display),
        Some(other) => Err(format!("unsupported format '{other}': expected 'value' or 'display'")),
    }
}

/// Core shared implementation for `getRangeTsv` and `getRange` (R11, R27, R28).
fn read_range_grid(
    cx: &mut App,
    sheet_name: &str,
    range_spec: &str,
    format: Option<&str>,
) -> Result<(Vec<Vec<Value>>, Vec<Vec<String>>), String> {
    let mode = parse_range_format(format)?;
    let (r0, c0, r1, c1) = parse_a1_range(range_spec)?;
    let rows = (r1 - r0 + 1) as usize;
    let cols = (c1 - c0 + 1) as usize;
    if rows.saturating_mul(cols) > 500_000 {
        return Err("requested range exceeds 500,000 cells".to_string());
    }
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
        if !editor.has_document || editor.kind() != Kind::Workbook {
            return Err("no workbook is open".to_string());
        }
        let presentation = editor.presentation();
        let wb = presentation.workbook.as_ref().ok_or_else(|| "not a workbook".to_string())?;
        let date1904 = wb.date1904;
        let sheet_idx = wb
            .sheet_index(sheet_name)
            .ok_or_else(|| format!("no sheet named {sheet_name}"))?;
        let slide_id = wb.sheets[sheet_idx]
            .slide
            .ok_or_else(|| format!("sheet {sheet_name} has no slide"))?;
        let slide = presentation
            .slide(slide_id)
            .ok_or_else(|| format!("sheet {sheet_name} slide missing"))?;
        let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(slide)
            .ok_or_else(|| format!("sheet {sheet_name} has no grid"))?;

        // Collect only cells inside the requested rectangle (single O(N) pass).
        let mut cell_map: HashMap<(u32, u32), (&CellValue, Option<&str>)> = HashMap::new();
        for cell in &sheet.cells {
            if cell.row >= r0 && cell.row <= r1 && cell.column >= c0 && cell.column <= c1 {
                let fmt = sheet
                    .styles
                    .get(cell.style as usize)
                    .and_then(|st| (!st.number_format.is_empty()).then_some(st.number_format.as_str()));
                cell_map.insert((cell.row, cell.column), (&cell.value, fmt));
            }
        }

        // limit-ok: bounded by the 500,000-cell cap checked above
        let mut json_rows = Vec::with_capacity(rows);
        // limit-ok: bounded by the 500,000-cell cap checked above
        let mut tsv_rows = Vec::with_capacity(rows);
        for r in r0..=r1 {
            // limit-ok: bounded by the 500,000-cell cap checked above
            let mut jrow = Vec::with_capacity(cols);
            // limit-ok: bounded by the 500,000-cell cap checked above
            let mut trow = Vec::with_capacity(cols);
            for c in c0..=c1 {
                let Some(&(val, num_fmt)) = cell_map.get(&(r, c)) else {
                    jrow.push(Value::Null);
                    trow.push(String::new());
                    continue;
                };
                match mode {
                    RangeFormat::Display => {
                        let code = num_fmt.unwrap_or("General");
                        let text = match val {
                            CellValue::Empty => String::new(),
                            CellValue::Error(e) => e.as_str().to_string(),
                            _ => ibis_calc::numfmt::format_text_only(val, code, date1904),
                        };
                        jrow.push(Value::String(text.clone()));
                        trow.push(sanitize_tsv_cell(&text));
                    }
                    RangeFormat::Value => match val {
                        CellValue::Empty => {
                            jrow.push(Value::Null);
                            trow.push(String::new());
                        }
                        CellValue::Text(s) => {
                            jrow.push(Value::String(s.clone()));
                            trow.push(sanitize_tsv_cell(s));
                        }
                        CellValue::Bool(b) => {
                            jrow.push(Value::Bool(*b));
                            trow.push(if *b { "TRUE".to_string() } else { "FALSE".to_string() });
                        }
                        CellValue::Error(e) => {
                            let s = e.as_str().to_string();
                            jrow.push(Value::String(s.clone()));
                            trow.push(s);
                        }
                        CellValue::Number(n) => {
                            if let Some(code) = num_fmt
                                && ibis_calc::numfmt::is_date_format(code)
                            {
                                let iso = format_iso_date(*n, date1904);
                                jrow.push(Value::String(iso.clone()));
                                trow.push(iso);
                            } else {
                                let plain = format_plain_number(*n);
                                jrow.push(serde_json::Number::from_f64(*n).map(Value::Number).unwrap_or(Value::Null));
                                trow.push(plain);
                            }
                        }
                    },
                }
            }
            json_rows.push(jrow);
            tsv_rows.push(trow);
        }
        Ok((json_rows, tsv_rows))
    })
    .unwrap_or_else(|| Err("the editor is not running".to_string()))
}

pub(crate) fn get_range_tsv(cx: &mut App, sheet: &str, range: &str, format: Option<&str>) -> Result<String, String> {
    let (_, tsv_rows) = read_range_grid(cx, sheet, range, format)?;
    Ok(tsv_rows.into_iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n"))
}

pub(crate) fn get_range_json(cx: &mut App, sheet: &str, range: &str, format: Option<&str>) -> Result<String, String> {
    let (json_rows, _) = read_range_grid(cx, sheet, range, format)?;
    Ok(Value::Array(json_rows.into_iter().map(Value::Array).collect()).to_string())
}

fn col_letters(mut col0: u32) -> String {
    let mut chars = Vec::new();
    loop {
        chars.push((b'A' + (col0 % 26) as u8) as char);
        if col0 < 26 {
            break;
        }
        col0 = col0 / 26 - 1;
    }
    chars.into_iter().rev().collect()
}

/// Convert high-level `{ categories, series }` into a 2D `data` grid for `*_insert_chart`.
fn categories_series_to_grid(categories: &[Value], series: &[Value]) -> Result<Vec<Vec<Value>>, String> {
    if series.is_empty() {
        return Err("series must not be empty".to_string());
    }
    let mut header = vec![Value::String(String::new())];
    // limit-ok: sized by in-memory JSON arguments already parsed
    let mut series_vals: Vec<&[Value]> = Vec::with_capacity(series.len());
    for (idx, s) in series.iter().enumerate() {
        let name = s
            .get("name")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Series {}", idx + 1));
        header.push(Value::String(name));
        let vals = s
            .get("values")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("series[{idx}].values must be an array"))?;
        series_vals.push(vals.as_slice());
    }
    // limit-ok: sized by in-memory JSON arguments already parsed
    let mut rows = Vec::with_capacity(categories.len() + 1);
    rows.push(header);
    for (i, cat) in categories.iter().enumerate() {
        // limit-ok: sized by in-memory JSON arguments already parsed
        let mut row = Vec::with_capacity(series.len() + 1);
        row.push(cat.clone());
        for vals in &series_vals {
            row.push(vals.get(i).cloned().unwrap_or(Value::Null));
        }
        rows.push(row);
    }
    Ok(rows)
}

/// R13 / R31: insert a chart in `xlsx`, `pptx`, or `docx` via the catalog's `*_insert_chart` tools.
pub(crate) fn insert_chart_json(cx: &mut App, args_json: &str) -> String {
    if editor_is_read_only(cx) {
        return read_only_err().to_string();
    }
    let args: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return err_json("invalid_argument", format!("invalid JSON: {e}")).to_string(),
    };
    let Some(obj) = args.as_object() else {
        return err_json("invalid_argument", "insertChart args must be an object").to_string();
    };
    let Some((doc_id, kind)) = active_doc_info(cx) else {
        return err_json("no_such_document", "no document is open").to_string();
    };
    let target_doc_id = obj
        .get("document_id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or(doc_id);
    let chart_kind = obj
        .get("kind")
        .or_else(|| obj.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("column");

    let inline_grid = match (obj.get("categories").and_then(Value::as_array), obj.get("series").and_then(Value::as_array)) {
        (Some(cats), Some(sers)) => match categories_series_to_grid(cats, sers) {
            Ok(g) => Some(g),
            Err(e) => return err_json("invalid_argument", e).to_string(),
        },
        _ => None,
    };

    match kind {
        Kind::Workbook => {
            let sheet_name = obj
                .get("sheet")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
                        editor
                            .presentation()
                            .workbook
                            .as_ref()
                            .and_then(|wb| wb.sheets.first().map(|s| s.name.clone()))
                    })
                    .flatten()
                });
            let Some(sheet_name) = sheet_name else {
                return err_json("no_such_sheet", "workbook has no sheet").to_string();
            };
            let data_range = if let Some(dr) = obj.get("data_range").and_then(Value::as_str) {
                dr.to_string()
            } else if let Some(grid) = inline_grid {
                // Place inline chart data past the rightmost used column so untouched cells stay intact (R25).
                let start_col = ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
                    let pres = editor.presentation();
                    let wb = pres.workbook.as_ref()?;
                    let idx = wb.sheet_index(&sheet_name)?;
                    let slide = pres.slide(wb.sheets[idx].slide?)?;
                    let sheet = ibis_doc_model::sheet_calc::sheet_of_slide(slide)?;
                    let max_c = sheet.cells.iter().filter(|c| !matches!(c.value, CellValue::Empty)).map(|c| c.column).max();
                    Some(max_c.map_or(0, |c| c + 2))
                })
                .flatten()
                .unwrap_or(0);
                let num_rows = grid.len() as u32;
                let num_cols = grid.first().map_or(1, Vec::len) as u32;
                let range_str = format!(
                    "{}1:{}{}",
                    col_letters(start_col),
                    col_letters(start_col + num_cols - 1),
                    num_rows
                );
                let set_res = run_command(
                    cx,
                    "xlsx_set_cells",
                    &json!({
                        "document_id": target_doc_id,
                        "sheet": sheet_name,
                        "range": range_str,
                        "values": grid,
                    }),
                );
                if set_res.get("ok").and_then(Value::as_bool) != Some(true) {
                    return set_res.to_string();
                }
                range_str
            } else {
                return err_json("invalid_argument", "xlsx insertChart requires data_range or categories+series").to_string();
            };
            let mut call = Map::new();
            call.insert("document_id".into(), Value::String(target_doc_id));
            call.insert("sheet".into(), Value::String(sheet_name));
            call.insert("kind".into(), Value::String(chart_kind.to_string()));
            call.insert("data_range".into(), Value::String(data_range));
            for key in ["series_in", "title", "legend", "frame"] {
                if let Some(v) = obj.get(key) {
                    call.insert(key.into(), v.clone());
                }
            }
            run_command(cx, "xlsx_insert_chart", &Value::Object(call)).to_string()
        }
        Kind::Presentation => {
            let slide_num = obj
                .get("slide")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .or_else(|| {
                    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
                        editor.presentation().slide_index(editor.current_slide).map(|i| i + 1)
                    })
                    .flatten()
                })
                .unwrap_or(1);
            let mut call = Map::new();
            call.insert("document_id".into(), Value::String(target_doc_id));
            call.insert("slide".into(), json!(slide_num));
            call.insert("kind".into(), Value::String(chart_kind.to_string()));
            if let Some(grid) = inline_grid {
                call.insert("data".into(), json!(grid));
                call.entry("series_in").or_insert_with(|| json!("columns"));
            } else if let Some(d) = obj.get("data") {
                call.insert("data".into(), d.clone());
            }
            for key in ["series_in", "title", "legend", "frame"] {
                if let Some(v) = obj.get(key) {
                    call.insert(key.into(), v.clone());
                }
            }
            run_command(cx, "pptx_insert_chart", &Value::Object(call)).to_string()
        }
        Kind::Document => {
            let mut call = Map::new();
            call.insert("document_id".into(), Value::String(target_doc_id));
            call.insert("kind".into(), Value::String(chart_kind.to_string()));
            if let Some(grid) = inline_grid {
                call.insert("data".into(), json!(grid));
                call.entry("series_in").or_insert_with(|| json!("columns"));
            } else if let Some(d) = obj.get("data") {
                call.insert("data".into(), d.clone());
            }
            for key in ["at", "series_in", "title", "legend", "width", "height"] {
                if let Some(v) = obj.get(key) {
                    call.insert(key.into(), v.clone());
                }
            }
            if !call.contains_key("at") {
                let default_at = ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
                    let flow = editor.presentation().flow.as_ref()?;
                    let paras: Vec<&ibis_doc_model::FlowParagraph> = flow
                        .body
                        .iter()
                        .filter_map(|b| match b {
                            Block::Paragraph(p) => Some(p),
                            _ => None,
                        })
                        .collect();
                    let idx = paras.len().saturating_sub(1);
                    let offset = paras
                        .get(idx)
                        .map_or(0, |p| p.runs.iter().map(|r| r.len()).sum::<usize>());
                    Some(json!({ "paragraph": idx, "offset": offset }))
                })
                .flatten()
                .unwrap_or_else(|| json!({ "paragraph": 0, "offset": 0 }));
                call.insert("at".into(), default_at);
            }
            run_command(cx, "docx_insert_chart", &Value::Object(call)).to_string()
        }
        _ => err_json("unsupported_operation", "insertChart is supported for docx, xlsx, and pptx").to_string(),
    }
}

/// R14 / R31: add a slide to the end of the active presentation, select it as current,
/// and optionally populate `title` and `body`.
pub(crate) fn add_slide_json(cx: &mut App, args_json: &str) -> String {
    if editor_is_read_only(cx) {
        return read_only_err().to_string();
    }
    let args: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return err_json("invalid_argument", format!("invalid JSON: {e}")).to_string(),
    };
    let Some((doc_id, kind)) = active_doc_info(cx) else {
        return err_json("no_such_document", "no document is open").to_string();
    };
    if kind != Kind::Presentation {
        return err_json("unsupported_operation", "addSlide requires a presentation (pptx)").to_string();
    }
    let mut add_args = Map::new();
    add_args.insert("document_id".into(), Value::String(doc_id.clone()));
    if let Some(layout) = args.get("layout").filter(|v| !v.is_null()) {
        add_args.insert("layout".into(), layout.clone());
    }
    let added = run_command(cx, "pptx_add_slide", &Value::Object(add_args));
    if added.get("ok").and_then(Value::as_bool) != Some(true) {
        return added.to_string();
    }
    let new_slide_num = added
        .get("value")
        .and_then(|v| v.get("slide"))
        .and_then(Value::as_u64)
        .unwrap_or(1) as usize;

    // Make the newly added slide the current slide so subsequent insertPicture without slideIndex lands here (R33 / S05).
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, cx| {
        if let Some(slide) = editor.presentation().slides.get(new_slide_num.saturating_sub(1)) {
            let sid = slide.id;
            editor.set_current_slide(sid);
            cx.notify();
        }
    });

    let title = args.get("title").and_then(Value::as_str);
    let body = args.get("body").and_then(Value::as_str);
    if title.is_some() || body.is_some() {
        // Locate placeholder shapes on the new slide; fall back to inserting text boxes if the layout has none.
        let (title_shape, body_shape, slide_pt) = ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
            let pres = editor.presentation();
            let slide = pres.slides.get(new_slide_num.saturating_sub(1))?;
            let size = pres.size_of(slide);
            let mut t_id = None;
            let mut b_id = None;
            for shape in &slide.shapes {
                let kind_ph = slide
                    .placeholders
                    .get(&shape.id)
                    .map(|p| p.placeholder.normalized());
                let has_text = shape.text_body().is_some();
                if t_id.is_none() && kind_ph == Some("title") {
                    t_id = Some(shape.id.0);
                } else if b_id.is_none() && matches!(kind_ph, Some("body" | "subTitle")) {
                    b_id = Some(shape.id.0);
                } else if has_text && t_id.is_none() && kind_ph.is_none() {
                    t_id = Some(shape.id.0);
                }
            }
            Some((
                t_id,
                b_id,
                (
                    size.width as f64 / EMU_PER_POINT as f64,
                    size.height as f64 / EMU_PER_POINT as f64,
                ),
            ))
        })
        .flatten()
        .unwrap_or((None, None, (720.0, 540.0)));

        if let Some(title_text) = title {
            let title_res = if let Some(shape_id) = title_shape {
                run_command(
                    cx,
                    "pptx_set_shape_text",
                    &json!({ "document_id": doc_id, "slide": new_slide_num, "shape": shape_id, "text": title_text }),
                )
            } else {
                run_command(
                    cx,
                    "pptx_insert_shape",
                    &json!({
                        "document_id": doc_id,
                        "slide": new_slide_num,
                        "kind": "text_box",
                        "frame": { "x": 36.0, "y": 36.0, "width": (slide_pt.0 - 72.0).max(100.0), "height": 72.0 },
                        "text": title_text,
                    }),
                )
            };
            if title_res.get("ok").and_then(Value::as_bool) != Some(true) {
                return title_res.to_string();
            }
        }
        if let Some(body_text) = body {
            let body_res = if let Some(shape_id) = body_shape {
                run_command(
                    cx,
                    "pptx_set_shape_text",
                    &json!({ "document_id": doc_id, "slide": new_slide_num, "shape": shape_id, "text": body_text }),
                )
            } else {
                run_command(
                    cx,
                    "pptx_insert_shape",
                    &json!({
                        "document_id": doc_id,
                        "slide": new_slide_num,
                        "kind": "text_box",
                        "frame": { "x": 36.0, "y": 124.0, "width": (slide_pt.0 - 72.0).max(100.0), "height": (slide_pt.1 - 160.0).max(100.0) },
                        "text": body_text,
                    }),
                )
            };
            if body_res.get("ok").and_then(Value::as_bool) != Some(true) {
                return body_res.to_string();
            }
        }
    }
    added.to_string()
}

/// Sniff PNG or JPEG magic bytes and pixel dimensions (supports RGB & CMYK JPEGs).
fn sniff_picture(data: &[u8]) -> Option<(MediaFormat, (u32, u32))> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") && data.len() >= 24 && &data[12..16] == b"IHDR" {
        let w = u32::from_be_bytes(data[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(data[20..24].try_into().ok()?);
        return (w > 0 && h > 0).then_some((MediaFormat::Png, (w, h)));
    }
    if data.starts_with(&[0xFF, 0xD8]) {
        let mut i = 2usize;
        while i + 9 < data.len() {
            if data[i] != 0xFF {
                return None;
            }
            let marker = data[i + 1];
            if marker == 0xFF {
                i += 1;
                continue;
            }
            if (0xD0..=0xD9).contains(&marker) || marker == 0x01 {
                i += 2;
                continue;
            }
            let length = u16::from_be_bytes([data[i + 2], data[i + 3]]) as usize;
            if length < 2 || i + 2 + length > data.len() {
                return None;
            }
            if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
                let h = u16::from_be_bytes([data[i + 5], data[i + 6]]) as u32;
                let w = u16::from_be_bytes([data[i + 7], data[i + 8]]) as u32;
                return (w > 0 && h > 0).then_some((MediaFormat::Jpeg, (w, h)));
            }
            i += 2 + length;
        }
    }
    None
}

/// R15 / R31 / R33: insert a picture from raw bytes with EXIF orientation applied and aspect-preserving fit.
pub(crate) fn insert_picture_json(cx: &mut App, bytes: Vec<u8>, args_json: &str) -> String {
    if editor_is_read_only(cx) {
        return read_only_err().to_string();
    }
    let args: Value = match serde_json::from_str(args_json) {
        Ok(v) => v,
        Err(e) => return err_json("invalid_argument", format!("invalid JSON: {e}")).to_string(),
    };
    let Some((format, (raw_w, raw_h))) = sniff_picture(&bytes) else {
        return err_json("unsupported_format", "bytes are not a supported PNG or JPEG picture").to_string();
    };
    let turn = ibis_formats::photo::PhotoTurn::of(format, &bytes);
    let (disp_px_w, disp_px_h) = turn.sides((raw_w as f64, raw_h as f64));
    let fit = args.get("fit").and_then(Value::as_str);
    if let Some(f) = fit
        && !matches!(f, "slide" | "page" | "none")
    {
        return err_json("invalid_argument", format!("unknown fit '{f}': expected 'slide', 'page', or 'none'")).to_string();
    }

    let result = ibis_office_shell::host_editor::with_editor(cx, |editor, window, cx| {
        if !editor.has_document {
            return err_json("no_such_document", "no document is open");
        }
        match editor.kind() {
            Kind::Presentation => {
                let slide_count = editor.presentation().slides.len();
                let target_idx = match args.get("slideIndex").filter(|v| !v.is_null()) {
                    Some(v) => {
                        let Some(n) = v.as_u64().map(|x| x as usize) else {
                            return err_json("invalid_argument", "slideIndex must be a 1-based positive integer");
                        };
                        if n == 0 || n > slide_count {
                            return err_json(
                                "out_of_range",
                                format!("slideIndex {n} is out of range (presentation has {slide_count} slides)"),
                            );
                        }
                        n - 1
                    }
                    None => editor
                        .presentation()
                        .slide_index(editor.current_slide)
                        .unwrap_or(0),
                };
                let (slide_id, slide_size, shape_index) = {
                    let pres = editor.presentation();
                    let slide = &pres.slides[target_idx];
                    (slide.id, pres.size_of(slide), slide.shapes.len())
                };
                let (sw, sh) = (slide_size.width as f64, slide_size.height as f64);
                let (shown_w, shown_h) = match fit.unwrap_or("slide") {
                    "none" => (disp_px_w * EMU_PER_96DPI_PIXEL, disp_px_h * EMU_PER_96DPI_PIXEL),
                    _ => {
                        let scale = (sw / disp_px_w).min(sh / disp_px_h);
                        (disp_px_w * scale, disp_px_h * scale)
                    }
                };
                let x = ((sw - shown_w) / 2.0).round() as i64;
                let y = ((sh - shown_h) / 2.0).round() as i64;
                let w = shown_w.round() as i64;
                let h = shown_h.round() as i64;

                let data: std::sync::Arc<[u8]> = bytes.into();
                let media = editor.document.ids().add_media(format, data.clone());
                editor.resources.add_shared_picture(media, format, &data);
                let shape_id = editor.document.ids().new_shape_id();
                let mut pic = Picture::new(media);
                pic.name = format!("Picture {}", shape_id.0);
                let mut shape = Shape::new(shape_id, EmuRect::new(x, y, w, h), ShapeKind::Picture(pic));
                turn.turn(&mut shape);
                editor.execute(
                    vec![
                        Command::InsertShape { slide: slide_id, shapes: vec![(shape_index, shape)] },
                        Command::SetAspectLocked { slide: slide_id, shape: shape_id, locked: true },
                    ],
                    cx,
                );
                editor.sync_open_documents_now(window, cx);
                cx.notify();
                ok_json(json!({
                    "slide": target_idx + 1,
                    "shape": shape_id.0,
                    "width": shown_w / EMU_PER_POINT as f64,
                    "height": shown_h / EMU_PER_POINT as f64,
                }))
            }
            Kind::Document => {
                let Some(flow) = editor.presentation().flow.as_ref() else {
                    return err_json("unsupported_operation", "document has no flow body");
                };
                let room_w = (flow.page.size.width - flow.page.left - flow.page.right).max(1) as f64;
                let room_h = (flow.page.size.height - flow.page.top - flow.page.bottom).max(1) as f64;
                let (w_emu, h_emu) = match fit.unwrap_or("page") {
                    "none" => (disp_px_w * EMU_PER_96DPI_PIXEL, disp_px_h * EMU_PER_96DPI_PIXEL),
                    _ => {
                        let scale = (room_w / disp_px_w).min(room_h / disp_px_h);
                        (disp_px_w * scale, disp_px_h * scale)
                    }
                };
                let Some(last_para) = flow.body.iter().rev().find_map(|b| match b {
                    Block::Paragraph(p) => Some(p),
                    _ => None,
                }) else {
                    return err_json("unsupported_operation", "document has no paragraph");
                };
                let offset = last_para.runs.iter().map(|r| r.len()).sum::<usize>();
                let at = FlowPos::new(last_para.id, offset);
                let data: std::sync::Arc<[u8]> = bytes.into();
                let media = editor.document.ids().add_media(format, data.clone());
                editor.resources.add_shared_picture(media, format, &data);
                let (w, h) = turn.sides((w_emu.round() as i64, h_emu.round() as i64));
                editor.execute(ibis_formats::photo::insert_in_text(at, media, EmuSize::new(w, h), turn).into_iter().map(Command::Flow).collect(), cx);
                editor.sync_open_documents_now(window, cx);
                cx.notify();
                ok_json(json!({
                    "width": w_emu / EMU_PER_POINT as f64,
                    "height": h_emu / EMU_PER_POINT as f64,
                }))
            }
            _ => err_json("unsupported_operation", "insertPicture is supported for pptx and docx"),
        }
    });
    result
        .unwrap_or_else(|| err_json("internal", "the editor is not running"))
        .to_string()
}

/// R16 / R17 / R25: export the active document as its native OOXML format (`docx`, `xlsx`, `pptx`),
/// stripped of VBA macros (`Source::without_macros`), without mutating the open document.
pub(crate) fn export_native_bytes(cx: &mut App, kind: &str) -> Result<(String, Vec<u8>), String> {
    let want_kind = ooxml_kind(kind).ok_or_else(|| format!("unsupported export kind: {kind}"))?;
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
        if !editor.has_document {
            return Err("no document is open".to_string());
        }
        if editor.kind() != want_kind {
            return Err(format!(
                "cannot export {} document as {kind}",
                editor.kind().own_extension()
            ));
        }
        let Some(source) = editor.source.as_deref() else {
            return Err("the document has no package source".to_string());
        };
        // Strip macros on a cloned source so the live editor's source & snapshot remain untouched (R17 / R25 / T34).
        let model = editor.presentation_for_save();
        let bytes = source
            .save_without_macros(&model, ibis_formats::SaveOptions::default())
            .map_err(|e| e.to_string())?;
        let (stem, _) = editor.name_parts();
        Ok((format!("{stem}.{kind}"), bytes))
    })
    .unwrap_or_else(|| Err("the editor is not running".to_string()))
}

/// Prepare a PDF export job for `exportBytes('pdf')` (R16 / R24 / R25).
#[cfg(target_family = "wasm")]
pub(crate) fn prepare_pdf_export(
    cx: &mut App,
) -> Result<(ibis_office_shell::format::PdfJob, String, String, Vec<String>), String> {
    ibis_office_shell::host_editor::with_editor(cx, |editor, _, _| {
        if !editor.has_document {
            return Err("no document is open".to_string());
        }
        editor.host_pdf_job()
    })
    .unwrap_or_else(|| Err("the editor is not running".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn k0295_list_commands_excludes_path_tools_and_matches_categories() {
        let cats: Vec<Value> = serde_json::from_str(&list_command_categories_json()).unwrap();
        assert_eq!(cats.len(), 10);
        let all: Vec<Value> = serde_json::from_str(&list_commands_json(None)).unwrap();
        assert!(all.len() >= 190, "expected ~200 web tools, got {}", all.len());
        for t in &all {
            let props = t["inputSchema"]["properties"].as_object().unwrap();
            assert!(!props.keys().any(|k| matches!(k.as_str(), "path" | "paths" | "folder") || k.ends_with("_path") || k.ends_with("_paths")), "path tool leaked: {}", t["name"]);
            assert!(t["readOnly"].is_boolean());
            assert!(t["returnsContent"].is_boolean());
        }
        for c in &cats {
            let id = c["id"].as_str().unwrap();
            let count = c["count"].as_u64().unwrap() as usize;
            let in_cat: Vec<Value> = serde_json::from_str(&list_commands_json(Some(id))).unwrap();
            assert_eq!(in_cat.len(), count, "category {id} count mismatch");
        }
        let none: Vec<Value> = serde_json::from_str(&list_commands_json(Some("no-such-category"))).unwrap();
        assert!(none.is_empty());
    }

    #[test]
    fn k0295_parse_a1_and_tsv_helpers() {
        assert_eq!(parse_a1_range("A1").unwrap(), (0, 0, 0, 0));
        assert_eq!(parse_a1_range("XFD1048576").unwrap(), (1_048_575, 16_383, 1_048_575, 16_383));
        assert!(parse_a1_range("A1048577").is_err());
        assert!(parse_a1_range("XFE1").is_err());
        assert!(parse_a1_range("A1:").is_err());
        assert_eq!(sanitize_tsv_cell("a\tb\r\nc\nd"), "a b c d");
        assert_eq!(format_iso_date(ibis_calc::eval::convert::serial_from_date(2026, 12, 21, false) as f64, false), "2026-12-21");
    }
}
