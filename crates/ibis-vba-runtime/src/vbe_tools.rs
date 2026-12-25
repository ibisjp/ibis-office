// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! VBE language tooling inside `ibis_vba.dll` (GitHub issue #252 Phase 3):
//! - Syntax diagnostics (`OP_VBE_DIAGNOSTICS`, T27)
//! - Code completion including VBA keywords, Excel OM members, project symbols, and D4 SQLite
//!   schema completion via `sqlite_schema` (`OP_VBE_COMPLETE`, D4)
//! - MS-OVBA `vbaProject.bin` CFB writer (`OP_VBE_WRITE_PROJECT_BIN`, T30 / R18)
//! - Macro recorder action-to-VBA code generator (`OP_VBE_RECORD_ACTIONS`, T29)

use std::collections::BTreeSet;
use std::io::{Cursor, Write};

use serde::{Deserialize, Serialize};

use crate::ovba_project::ParsedProjectModule;
use crate::protocol::{LoadModulesRequest, ModuleSpec, SandboxConfig};
use crate::sqlite_schema;

const MAX_COMPLETION_ITEMS: usize = 128;
const MAX_RECORDED_ACTIONS: usize = 4096;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DiagnosticItem {
    pub(crate) module: String,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) message: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DiagnosticsResponse {
    pub(crate) ok: bool,
    pub(crate) diagnostics: Vec<DiagnosticItem>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct CompletionRequest {
    #[serde(default)]
    pub(crate) module_name: String,
    pub(crate) source: String,
    #[serde(default)]
    pub(crate) line: usize,
    #[serde(default)]
    pub(crate) column: usize,
    #[serde(default)]
    pub(crate) prefix: Option<String>,
    #[serde(default)]
    pub(crate) sqlite_db_path: Option<String>,
    #[serde(default)]
    pub(crate) sandbox: Option<SandboxConfig>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CompletionItem {
    pub(crate) label: String,
    /// `"keyword"` | `"member"` | `"procedure"` | `"sqlite_table"` | `"sqlite_column"`
    pub(crate) kind: String,
    pub(crate) detail: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CompletionResponse {
    pub(crate) items: Vec<CompletionItem>,
    pub(crate) sqlite_error: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RecordedAction {
    /// `"set_value"` | `"set_formula"` | `"set_bold"` | `"set_italic"` | `"set_fill"`
    /// | `"set_font_color"` | `"set_number_format"` | `"paste_range"` | `"add_sheet"` | `"rename_sheet"`
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) sheet: String,
    #[serde(default)]
    pub(crate) address: String,
    #[serde(default)]
    pub(crate) src_address: String,
    #[serde(default)]
    pub(crate) text: String,
    #[serde(default)]
    pub(crate) number: Option<f64>,
    #[serde(default)]
    pub(crate) flag: Option<bool>,
    #[serde(default)]
    pub(crate) rgb: Option<u32>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RecordMacroRequest {
    #[serde(default = "default_macro_name")]
    pub(crate) macro_name: String,
    #[serde(default)]
    pub(crate) actions: Vec<RecordedAction>,
}

fn default_macro_name() -> String {
    "Macro1".to_owned()
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct RecordMacroResponse {
    pub(crate) macro_name: String,
    pub(crate) source: String,
}

/// Check syntax diagnostics across all provided modules.
pub(crate) fn check_diagnostics(req: &LoadModulesRequest) -> DiagnosticsResponse {
    let mut diagnostics = Vec::new();
    for m in &req.modules {
        if let Err(err) = ibis_vba::parse_module(&m.source) {
            let (line, column) = offset_to_line_col(&m.source, err.range.start);
            diagnostics.push(DiagnosticItem {
                module: m.name.clone(),
                line,
                column,
                message: err.message,
            });
        }
    }
    DiagnosticsResponse {
        ok: diagnostics.is_empty(),
        diagnostics,
    }
}

fn offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let clamped = offset.min(source.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for ch in source[..clamped].chars() {
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

/// Compute VBE completion items (VBA keywords, Excel OM members, project procs, D4 SQLite schema).
pub(crate) fn compute_completions(
    req: &CompletionRequest,
    loaded_modules: &[ParsedProjectModule],
    session_sandbox: &SandboxConfig,
) -> CompletionResponse {
    let mut items: Vec<CompletionItem> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut sqlite_error: Option<String> = None;

    let (qualifier, raw_prefix) = extract_context_token(&req.source, req.line, req.column, req.prefix.as_deref());
    let prefix_lower = raw_prefix.to_ascii_lowercase();

    let mut push_item = |label: String, kind: &str, detail: &str| {
        if items.len() >= MAX_COMPLETION_ITEMS {
            return;
        }
        let key = format!("{}:{}", kind, label.to_ascii_lowercase());
        if !prefix_lower.is_empty() && !label.to_ascii_lowercase().starts_with(&prefix_lower) {
            return;
        }
        if seen.insert(key) {
            items.push(CompletionItem {
                label,
                kind: kind.to_owned(),
                detail: detail.to_owned(),
            });
        }
    };

    // 1. D4 SQLite schema completion when a SQLite DB path is provided (strictly sandboxed!).
    if let Some(db_path) = req.sqlite_db_path.as_deref().filter(|s| !s.trim().is_empty()) {
        let cfg = req.sandbox.as_ref().unwrap_or(session_sandbox);
        match sqlite_schema::inspect_sandboxed_sqlite(cfg, db_path) {
            Ok(catalog) => {
                let qual_lower = qualifier.as_deref().map(str::to_ascii_lowercase);
                for tbl in &catalog.tables {
                    if let Some(ref q) = qual_lower {
                        if tbl.name.eq_ignore_ascii_case(q) {
                            for col in &tbl.columns {
                                push_item(
                                    col.clone(),
                                    "sqlite_column",
                                    &format!("SQLite column ({}.{})", tbl.name, col),
                                );
                            }
                        }
                    } else {
                        push_item(
                            tbl.name.clone(),
                            "sqlite_table",
                            &format!("SQLite {}", tbl.kind),
                        );
                        for col in &tbl.columns {
                            push_item(
                                col.clone(),
                                "sqlite_column",
                                &format!("SQLite column ({})", tbl.name),
                            );
                        }
                    }
                }
            }
            Err(err) => {
                sqlite_error = Some(err);
            }
        }
    }

    // 2. Member completions when after a dot qualifier (`Range.`, `Worksheets.`, `Application.`, etc.).
    if let Some(ref qual) = qualifier {
        let q = qual.to_ascii_lowercase();
        let members: &[(&str, &str)] = if q.contains("range") || q == "cells" || q == "activecell" || q == "selection" {
            &[
                ("Value", "Range.Value"),
                ("Value2", "Range.Value2"),
                ("Text", "Range.Text"),
                ("Formula", "Range.Formula"),
                ("Formula2", "Range.Formula2"),
                ("FormulaArray", "Range.FormulaArray"),
                ("NumberFormat", "Range.NumberFormat"),
                ("Font", "Range.Font"),
                ("Interior", "Range.Interior"),
                ("Borders", "Range.Borders"),
                ("Offset", "Range.Offset(RowOffset, ColumnOffset)"),
                ("Resize", "Range.Resize(RowSize, ColumnSize)"),
                ("End", "Range.End(Direction)"),
                ("CurrentRegion", "Range.CurrentRegion"),
                ("Find", "Range.Find(What)"),
                ("Replace", "Range.Replace(What, Replacement)"),
                ("Sort", "Range.Sort(...)"),
                ("AutoFill", "Range.AutoFill(Destination)"),
                ("AutoFilter", "Range.AutoFilter(...)"),
                ("RemoveDuplicates", "Range.RemoveDuplicates(...)"),
                ("Copy", "Range.Copy(Destination)"),
                ("PasteSpecial", "Range.PasteSpecial(...)"),
                ("Clear", "Range.Clear"),
                ("ClearContents", "Range.ClearContents"),
                ("ClearFormats", "Range.ClearFormats"),
                ("Merge", "Range.Merge"),
                ("UnMerge", "Range.UnMerge"),
                ("Row", "Range.Row"),
                ("Column", "Range.Column"),
                ("Count", "Range.Count"),
                ("Address", "Range.Address"),
                ("Locked", "Range.Locked"),
            ]
        } else if q.contains("worksheet") || q == "ws" || q == "activesheet" {
            &[
                ("Name", "Worksheet.Name"),
                ("Range", "Worksheet.Range(Address)"),
                ("Cells", "Worksheet.Cells(Row, Col)"),
                ("Rows", "Worksheet.Rows"),
                ("Columns", "Worksheet.Columns"),
                ("UsedRange", "Worksheet.UsedRange"),
                ("ListObjects", "Worksheet.ListObjects"),
                ("ChartObjects", "Worksheet.ChartObjects"),
                ("PivotTables", "Worksheet.PivotTables"),
                ("Shapes", "Worksheet.Shapes"),
                ("PageSetup", "Worksheet.PageSetup"),
                ("Protect", "Worksheet.Protect"),
                ("Unprotect", "Worksheet.Unprotect"),
                ("Activate", "Worksheet.Activate"),
                ("Calculate", "Worksheet.Calculate"),
            ]
        } else if q == "application" {
            &[
                ("Workbooks", "Application.Workbooks"),
                ("ActiveWorkbook", "Application.ActiveWorkbook"),
                ("ThisWorkbook", "Application.ThisWorkbook"),
                ("Worksheets", "Application.Worksheets"),
                ("ActiveSheet", "Application.ActiveSheet"),
                ("ActiveCell", "Application.ActiveCell"),
                ("Selection", "Application.Selection"),
                ("WorksheetFunction", "Application.WorksheetFunction"),
                ("Evaluate", "Application.Evaluate(Formula)"),
                ("ScreenUpdating", "Application.ScreenUpdating"),
                ("Calculation", "Application.Calculation"),
                ("DisplayAlerts", "Application.DisplayAlerts"),
                ("Version", "Application.Version"),
            ]
        } else if q == "worksheetfunction" {
            &[
                ("Sum", "WorksheetFunction.Sum"),
                ("Average", "WorksheetFunction.Average"),
                ("Count", "WorksheetFunction.Count"),
                ("CountIf", "WorksheetFunction.CountIf"),
                ("SumIf", "WorksheetFunction.SumIf"),
                ("VLookup", "WorksheetFunction.VLookup"),
                ("XLookup", "WorksheetFunction.XLookup"),
                ("Index", "WorksheetFunction.Index"),
                ("Match", "WorksheetFunction.Match"),
                ("Min", "WorksheetFunction.Min"),
                ("Max", "WorksheetFunction.Max"),
                ("Round", "WorksheetFunction.Round"),
            ]
        } else if q == "font" {
            &[
                ("Bold", "Font.Bold"),
                ("Italic", "Font.Italic"),
                ("Name", "Font.Name"),
                ("Size", "Font.Size"),
                ("Color", "Font.Color"),
            ]
        } else if q == "interior" {
            &[
                ("Color", "Interior.Color"),
                ("ColorIndex", "Interior.ColorIndex"),
            ]
        } else {
            &[]
        };
        for &(m, detail) in members {
            push_item(m.to_owned(), "member", detail);
        }
        return CompletionResponse { items, sqlite_error };
    }

    // 3. Project procedures across loaded modules and current source.
    for m in loaded_modules {
        for proc_name in extract_proc_names(&m.source) {
            push_item(proc_name, "procedure", &format!("Module {}", m.name));
        }
    }
    for proc_name in extract_proc_names(&req.source) {
        let label = if req.module_name.is_empty() {
            "Current module".to_owned()
        } else {
            format!("Module {}", req.module_name)
        };
        push_item(proc_name, "procedure", &label);
    }

    // 4. Core VBA keywords and Excel globals.
    const KEYWORDS: &[&str] = &[
        "Sub", "Function", "End Sub", "End Function", "Public", "Private", "Dim", "As",
        "Set", "Let", "Const", "If", "Then", "Else", "ElseIf", "End If", "For", "Each",
        "In", "Next", "Do", "While", "Loop", "Until", "Select Case", "End Select", "With",
        "End With", "On Error Resume Next", "On Error GoTo", "Err", "Debug.Print",
        "Worksheets", "Workbooks", "ThisWorkbook", "ActiveWorkbook", "ActiveSheet",
        "Range", "Cells", "Application", "CreateObject", "MsgBox", "Format",
        "Long", "Double", "String", "Boolean", "Variant", "Object", "Date", "Currency",
    ];
    for &kw in KEYWORDS {
        push_item(kw.to_owned(), "keyword", "VBA");
    }

    CompletionResponse { items, sqlite_error }
}

fn extract_context_token(
    source: &str,
    line: usize,
    column: usize,
    explicit_prefix: Option<&str>,
) -> (Option<String>, String) {
    if let Some(p) = explicit_prefix {
        if let Some((q, tail)) = p.rsplit_once('.') {
            return (Some(q.trim().to_owned()), tail.trim().to_owned());
        }
        return (None, p.trim().to_owned());
    }
    let line_text = if line == 0 {
        source.lines().last().unwrap_or("")
    } else {
        source.lines().nth(line.saturating_sub(1)).unwrap_or("")
    };
    let upto: String = if column == 0 {
        line_text.to_owned()
    } else {
        line_text.chars().take(column.saturating_sub(1)).collect()
    };
    let trimmed_end = upto.trim_end_matches(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.');
    let token_start = trimmed_end
        .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.')
        .map_or(0, |i| i + 1);
    let token = &trimmed_end[token_start..];
    if let Some((q, tail)) = token.rsplit_once('.') {
        let qual = q.rsplit('.').next().unwrap_or(q);
        (Some(qual.to_owned()), tail.to_owned())
    } else {
        (None, token.to_owned())
    }
}

fn extract_proc_names(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        for kw in ["public sub ", "private sub ", "sub ", "public function ", "private function ", "function "] {
            if lower.starts_with(kw) {
                let rest = trimmed[kw.len()..].trim();
                let name_end = rest
                    .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .unwrap_or(rest.len());
                let name = &rest[..name_end];
                if !name.is_empty() {
                    out.push(name.to_owned());
                }
                break;
            }
        }
    }
    out
}

/// Generate clean runnable VBA source from recorded spreadsheet actions (`T29`).
pub(crate) fn generate_recorded_macro(req: &RecordMacroRequest) -> RecordMacroResponse {
    let name = sanitize_vba_ident(&req.macro_name, "Macro1");
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("Public Sub {name}()"));
    lines.push("    Dim ws As Object".to_owned());
    lines.push("    Set ws = ActiveSheet".to_owned());

    for action in req.actions.iter().take(MAX_RECORDED_ACTIONS) {
        let target_ws = if action.sheet.is_empty() {
            "ws".to_owned()
        } else {
            format!("Worksheets(\"{}\")", escape_vba_string(&action.sheet))
        };
        let addr = if action.address.is_empty() {
            "A1".to_owned()
        } else {
            escape_vba_string(&action.address)
        };
        match action.kind.as_str() {
            "set_value" => {
                if let Some(num) = action.number {
                    lines.push(format!("    {target_ws}.Range(\"{addr}\").Value = {num}"));
                } else if let Some(b) = action.flag {
                    let lit = if b { "True" } else { "False" };
                    lines.push(format!("    {target_ws}.Range(\"{addr}\").Value = {lit}"));
                } else {
                    lines.push(format!(
                        "    {target_ws}.Range(\"{addr}\").Value = \"{}\"",
                        escape_vba_string(&action.text)
                    ));
                }
            }
            "set_formula" => {
                let f = if action.text.starts_with('=') {
                    action.text.clone()
                } else {
                    format!("={}", action.text)
                };
                lines.push(format!(
                    "    {target_ws}.Range(\"{addr}\").Formula = \"{}\"",
                    escape_vba_string(&f)
                ));
            }
            "set_bold" => {
                let lit = if action.flag.unwrap_or(true) { "True" } else { "False" };
                lines.push(format!("    {target_ws}.Range(\"{addr}\").Font.Bold = {lit}"));
            }
            "set_italic" => {
                let lit = if action.flag.unwrap_or(true) { "True" } else { "False" };
                lines.push(format!("    {target_ws}.Range(\"{addr}\").Font.Italic = {lit}"));
            }
            "set_fill" => {
                let rgb = action.rgb.unwrap_or(0xFFFF00);
                let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
                lines.push(format!(
                    "    {target_ws}.Range(\"{addr}\").Interior.Color = RGB({r}, {g}, {b})"
                ));
            }
            "set_font_color" => {
                let rgb = action.rgb.unwrap_or(0x000000);
                let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
                lines.push(format!(
                    "    {target_ws}.Range(\"{addr}\").Font.Color = RGB({r}, {g}, {b})"
                ));
            }
            "set_number_format" => {
                lines.push(format!(
                    "    {target_ws}.Range(\"{addr}\").NumberFormat = \"{}\"",
                    escape_vba_string(&action.text)
                ));
            }
            "paste_range" => {
                let src = if action.src_address.is_empty() {
                    "A1".to_owned()
                } else {
                    escape_vba_string(&action.src_address)
                };
                lines.push(format!(
                    "    {target_ws}.Range(\"{src}\").Copy {target_ws}.Range(\"{addr}\")"
                ));
            }
            "add_sheet" => {
                lines.push("    Worksheets.Add".to_owned());
                if !action.text.is_empty() {
                    lines.push(format!(
                        "    ActiveSheet.Name = \"{}\"",
                        escape_vba_string(&action.text)
                    ));
                }
            }
            "rename_sheet" if !action.text.is_empty() => {
                lines.push(format!(
                    "    {target_ws}.Name = \"{}\"",
                    escape_vba_string(&action.text)
                ));
            }
            _ => {}
        }
    }

    lines.push("End Sub".to_owned());
    lines.push(String::new());
    RecordMacroResponse {
        macro_name: name,
        source: lines.join("\n"),
    }
}

fn sanitize_vba_ident(raw: &str, fallback: &str) -> String {
    let mut out: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .take(31)
        .collect();
    if out.is_empty() || out.as_bytes()[0].is_ascii_digit() {
        out = fallback.to_owned();
    }
    out
}

fn escape_vba_string(s: &str) -> String {
    s.replace('"', "\"\"").replace('\r', "").replace('\n', " ")
}

/// Write VBA modules into a valid MS-OVBA `vbaProject.bin` CFB binary (`T30` / `R18`).
///
/// Uses UTF-8 (CodePage 65001) and spec-compliant MS-OVBA RLE compression so `ovba::open_project`
/// and Excel read back every module's exact source losslessly (including Japanese text).
pub(crate) fn write_vba_project_bin(modules: &[ModuleSpec]) -> Result<Vec<u8>, String> {
    let cursor = Cursor::new(Vec::new());
    let mut comp = cfb::CompoundFile::create(cursor).map_err(|e| format!("cfb create failed: {e}"))?;

    comp.create_storage("/VBA")
        .map_err(|e| format!("cfb create /VBA failed: {e}"))?;

    // 1. `VBA/_VBA_PROJECT` minimal version header (MS-OVBA 2.3.4.1).
    {
        let mut s = comp
            .create_stream("/VBA/_VBA_PROJECT")
            .map_err(|e| format!("create _VBA_PROJECT failed: {e}"))?;
        s.write_all(&[0xCC, 0x61, 0xFF, 0xFF, 0x00, 0xFF, 0xFF])
            .map_err(|e| format!("write _VBA_PROJECT failed: {e}"))?;
    }

    // 2. Build `PROJECT` stream + uncompressed `VBA/dir` stream + each compressed module stream.
    let mut project_txt = String::from("ID=\"{00000000-0000-0000-0000-000000000000}\"\r\n");
    let mut dir_raw: Vec<u8> = Vec::new();

    // PROJECTINFORMATION (MS-OVBA 2.3.4.2.1)
    push_dir_rec(&mut dir_raw, 0x0001, &1u32.to_le_bytes()); // SysKind = Win32
    push_dir_rec(&mut dir_raw, 0x0002, &0x0409u32.to_le_bytes()); // Lcid
    push_dir_rec(&mut dir_raw, 0x0014, &0x0409u32.to_le_bytes()); // LcidInvoke
    push_dir_rec(&mut dir_raw, 0x0003, &65001u16.to_le_bytes()); // CodePage = UTF-8
    push_dir_rec(&mut dir_raw, 0x0004, b"VBAProject"); // ProjectName
    push_dir_rec(&mut dir_raw, 0x0005, b""); // DocString
    push_dir_rec(&mut dir_raw, 0x0040, b""); // DocStringUnicode
    push_dir_rec(&mut dir_raw, 0x0006, b""); // HelpFile1
    push_dir_rec(&mut dir_raw, 0x003D, b""); // HelpFile2
    push_dir_rec(&mut dir_raw, 0x0007, &0u32.to_le_bytes()); // HelpContext
    push_dir_rec(&mut dir_raw, 0x0008, &0u32.to_le_bytes()); // LibFlags
    // Version record 0x0009: Size is ALWAYS 4, followed by u32 Major + u16 Minor (MS-OVBA 2.3.4.2.1.11).
    dir_raw.extend_from_slice(&0x0009u16.to_le_bytes());
    dir_raw.extend_from_slice(&4u32.to_le_bytes());
    dir_raw.extend_from_slice(&1u32.to_le_bytes());
    dir_raw.extend_from_slice(&0u16.to_le_bytes());
    push_dir_rec(&mut dir_raw, 0x000C, b""); // Constants
    push_dir_rec(&mut dir_raw, 0x003C, b""); // ConstantsUnicode

    // PROJECTMODULES (MS-OVBA 2.3.4.2.3)
    let mod_count = u16::try_from(modules.len()).map_err(|_| "too many VBA modules")?;
    push_dir_rec(&mut dir_raw, 0x000F, &mod_count.to_le_bytes());
    push_dir_rec(&mut dir_raw, 0x0013, &0xFFFFu16.to_le_bytes()); // ProjectCookie

    let mut used_names: BTreeSet<String> = BTreeSet::new();
    for (idx, m) in modules.iter().enumerate() {
        let mut name = sanitize_vba_ident(&m.name, &format!("Module{}", idx + 1));
        if !used_names.insert(name.to_ascii_lowercase()) {
            name = format!("Module{}", idx + 1);
            used_names.insert(name.to_ascii_lowercase());
        }
        let is_doc_or_class = m.kind.eq_ignore_ascii_case("workbook")
            || m.kind.eq_ignore_ascii_case("worksheet")
            || m.kind.eq_ignore_ascii_case("sheet")
            || m.kind.eq_ignore_ascii_case("class")
            || name.eq_ignore_ascii_case("ThisWorkbook");

        if m.kind.eq_ignore_ascii_case("class") {
            project_txt.push_str(&format!("Class={name}\r\n"));
        } else if is_doc_or_class {
            project_txt.push_str(&format!("Document={name}/&H00000000\r\n"));
        } else {
            project_txt.push_str(&format!("Module={name}\r\n"));
        }

        let name_bytes = name.as_bytes();
        let name_utf16: Vec<u8> = name
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();

        push_dir_rec(&mut dir_raw, 0x0019, name_bytes); // ModuleName
        push_dir_rec(&mut dir_raw, 0x0047, &name_utf16); // ModuleNameUnicode
        push_dir_rec(&mut dir_raw, 0x001A, name_bytes); // StreamName
        push_dir_rec(&mut dir_raw, 0x0032, &name_utf16); // StreamNameUnicode
        push_dir_rec(&mut dir_raw, 0x001C, b""); // DocString
        push_dir_rec(&mut dir_raw, 0x0048, b""); // DocStringUnicode
        push_dir_rec(&mut dir_raw, 0x0031, &0u32.to_le_bytes()); // TextOffset = 0
        push_dir_rec(&mut dir_raw, 0x001E, &0u32.to_le_bytes()); // HelpContext
        push_dir_rec(&mut dir_raw, 0x002C, &0xFFFFu16.to_le_bytes()); // Cookie
        let type_id: u16 = if is_doc_or_class { 0x0022 } else { 0x0021 };
        push_dir_rec(&mut dir_raw, type_id, &[]);
        push_dir_rec(&mut dir_raw, 0x002B, &[]); // ModuleTerminator

        // Module stream source: prepend `Attribute VB_Name` if not already present, CRLF endings.
        let mut full_src = String::new();
        if !m.source.trim_start().to_ascii_lowercase().starts_with("attribute vb_name") {
            full_src.push_str(&format!("Attribute VB_Name = \"{name}\"\r\n"));
        }
        let normalized = m.source.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
        full_src.push_str(&normalized);
        if !full_src.ends_with("\r\n") {
            full_src.push_str("\r\n");
        }
        let compressed_mod = compress_ovba(full_src.as_bytes());
        let stream_path = format!("/VBA/{name}");
        let mut ms = comp
            .create_stream(&stream_path)
            .map_err(|e| format!("create {stream_path} failed: {e}"))?;
        ms.write_all(&compressed_mod)
            .map_err(|e| format!("write {stream_path} failed: {e}"))?;
    }

    push_dir_rec(&mut dir_raw, 0x0010, &[]); // ProjectTerminator
    project_txt.push_str("Name=\"VBAProject\"\r\n");

    let compressed_dir = compress_ovba(&dir_raw);
    {
        let mut ds = comp
            .create_stream("/VBA/dir")
            .map_err(|e| format!("create /VBA/dir failed: {e}"))?;
        ds.write_all(&compressed_dir)
            .map_err(|e| format!("write /VBA/dir failed: {e}"))?;
    }
    {
        let mut ps = comp
            .create_stream("/PROJECT")
            .map_err(|e| format!("create /PROJECT failed: {e}"))?;
        ps.write_all(project_txt.as_bytes())
            .map_err(|e| format!("write /PROJECT failed: {e}"))?;
    }

    comp.flush().map_err(|e| format!("cfb flush failed: {e}"))?;
    Ok(comp.into_inner().into_inner())
}

fn push_dir_rec(out: &mut Vec<u8>, id: u16, data: &[u8]) {
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(data);
}

/// Spec-compliant MS-OVBA RLE container compression ([MS-OVBA] §2.4.1.3.1).
///
/// Splits input into <= 4096-byte chunks and encodes each chunk using literal token sequences
/// (`FlagByte = 0x00` + up to 8 literal bytes) with `CompressedChunkFlag = 1`, which handles any
/// chunk size cleanly and decompresses identically in `ovba` and Microsoft Excel.
fn compress_ovba(input: &[u8]) -> Vec<u8> {
    const MAX_OVBA_STREAM_BYTES: usize = 16 * 1024 * 1024;
    let bounded = &input[..input.len().min(MAX_OVBA_STREAM_BYTES)];
    let cap = (bounded.len() + bounded.len() / 8 + 16).min(MAX_OVBA_STREAM_BYTES + MAX_OVBA_STREAM_BYTES / 8 + 16);
    // limit-ok: bounded by MAX_OVBA_STREAM_BYTES (16 MiB MS-OVBA stream cap)
    let mut out = Vec::with_capacity(cap);
    out.push(0x01); // SignatureByte
    if bounded.is_empty() {
        return out;
    }
    // Each 4096-byte raw chunk expands to 4096 + 512 = 4608 bytes if literal-only, which exceeds
    // the 4096-byte compressed chunk data max (12-bit size). Using 3584-byte chunks gives at most
    // 3584 + 448 = 4032 bytes (<= 4096), safely within the 12-bit header field!
    const CHUNK_RAW_CAP: usize = 3584;
    const CHUNK_OUT_CAP: usize = CHUNK_RAW_CAP + CHUNK_RAW_CAP / 8 + 2;
    for chunk in bounded.chunks(CHUNK_RAW_CAP) {
        let mut chunk_data = Vec::with_capacity(CHUNK_OUT_CAP);
        for group in chunk.chunks(8) {
            chunk_data.push(0x00); // all 8 tokens are literal bytes
            chunk_data.extend_from_slice(group);
        }
        // CompressedChunkHeader: bits 0..11 = (chunk_data.len() - 1), bits 12..14 = 0b011, bit 15 = 1
        let size_field = (chunk_data.len() - 1) as u16;
        let header = (size_field & 0x0FFF) | 0xB000;
        out.extend_from_slice(&header.to_le_bytes());
        out.extend_from_slice(&chunk_data);
    }
    out
}
