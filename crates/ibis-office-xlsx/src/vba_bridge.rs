// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Thin host bridge inside `ibis-office-xlsx` connecting [`BaseEditor`] (`ibis-doc-model` +
//! `ibis-formats` + `shell::vba_trust`) to the on-demand `ibis_vba` dynamic library via
//! [`ibis_vba_abi::IbisVbaHostVtable`] (GitHub issue #252 Phase 2).
//!
//! This module depends **only** on `ibis-vba-abi` (never `ibis-vba` or `ibis-vba-runtime`,
//! enforced by rule test `RT1`). All workbook edits emitted by a macro run are translated into a
//! single `Document::execute(commands)` batch so Undo/Redo is strictly 1 step (`T15`).

use std::collections::HashMap;
use std::ffi::c_void;
use std::path::Path;

use gpui_kit::*;
use ibis_doc_model::sheet_command::Axis;
use ibis_doc_model::{
    Border, BorderLine, CellEdit, CellError, CellInput, CellRange, CellValue, Command, Edge, Presentation, Rgb,
    ShapeId, ShapeKind, Sheet, SheetCommand, SheetState, WorkbookSheet, SheetComment, SheetProtection, Slide, SlideId, StyleChange,
};
use ibis_vba_abi::{
    HOST_OP_APPLY_BATCH, HOST_OP_GET_WORKBOOK_SNAPSHOT, HOST_OP_MEASURE_TEXT, HOST_OP_REQUEST_EXTERNAL_ADODB,
    IBIS_VBA_ERR_HOST, IBIS_VBA_OK, IbisVbaBuf, IbisVbaHostVtable,
};
use serde_json::{Value as Json, json};

use crate::ext::*;
use crate::shell::editor::BaseEditor;
use crate::vba_loader::{self, VbaCallError, VbaLoadError, VbaRuntime};

/// Outcome of running a workbook macro inside `BaseEditor`.
#[derive(Clone, Debug)]
pub struct VbaMacroRunOutcome {
    pub value_text: String,
    pub immediate_output: Vec<String>,
    pub mutations_applied: usize,
    pub auto_macros_run: Vec<String>,
    pub external_adodb_blocked: Option<String>,
}

/// Combined error returned when enabling or running a workbook macro.
#[derive(Clone, Debug)]
pub enum VbaRunError {
    Load(VbaLoadError),
    Call(VbaCallError),
    Apply(String),
    NoVbaProject,
    /// The workbook's macros are disabled (`macros_are_disabled`).
    Disabled,
}

impl std::fmt::Display for VbaRunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Load(e) => write!(f, "{e}"),
            Self::Call(e) => write!(f, "{e}"),
            Self::Apply(msg) => write!(f, "{msg}"),
            Self::NoVbaProject => write!(f, "workbook has no embedded VBA project"),
            Self::Disabled => write!(f, "{}", disabled_message()),
        }
    }
}

fn editor_path(editor: &BaseEditor) -> Option<&Path> {
    #[cfg(not(target_family = "wasm"))]
    {
        editor.path.as_deref()
    }
    #[cfg(target_family = "wasm")]
    {
        let _ = editor;
        None
    }
}

/// The sheet a slide shows: its place among the workbook's sheets, and its name. A hidden sheet and a chart sheet have a place and no slide, so a slide's
/// number is not its sheet's (#252: a macro wrote to the sheet beside the one it named).
pub(crate) fn sheet_of_slide(pres: &Presentation, slide: SlideId) -> Option<(usize, &str)> {
    pres.workbook.as_deref()?.sheets.iter().enumerate().find(|(_, s)| s.slide == Some(slide)).map(|(place, s)| (place, s.name.as_str()))
}

/// `sheet_of_slide`; for a slide the workbook has no sheet for, its own number `idx` and the name of that.
fn sheet_place_and_name(pres: &Presentation, idx: usize, slide: SlideId) -> (usize, String) {
    sheet_of_slide(pres, slide).map_or_else(|| (idx, format!("Sheet{}", idx + 1)), |(place, name)| (place, name.to_owned()))
}

/// The code names of the sheets (`Sheet1.Range(...)` in a macro), in the workbook's order.
enum CodeNames {
    /// A workbook with no file: `Sheet` and the place, as Excel names a new workbook's.
    ByPlace,
    /// As the file has them; empty for a sheet that has none.
    Of(Vec<String>),
    /// The sheets are not as the file has them any more, or could not be read; those the file has.
    Unknown(Vec<String>),
}

fn code_names(editor: &BaseEditor) -> CodeNames {
    let Some(wb) = editor.presentation().workbook.as_deref() else { return CodeNames::ByPlace };
    let Some(source) = editor.source.as_deref().filter(|s| !s.preserves_blank_baseline()) else { return CodeNames::ByPlace };
    let Ok(file) = code_names_of_file(source) else { return CodeNames::Unknown(Vec::new()) };
    if editor_path(editor).is_none() && file.iter().all(|(_, code)| code.is_empty()) {
        return CodeNames::ByPlace;
    }
    let same = file.iter().map(|(name, _)| name.as_str()).eq(wb.sheets.iter().map(|s| s.name.as_str()));
    let codes = file.into_iter().map(|(_, code)| code).collect();
    if same { CodeNames::Of(codes) } else { CodeNames::Unknown(codes) }
}

/// The name and the `codeName` of each sheet of the file as it was read (`source` saved with no change is the file itself).
fn code_names_of_file(source: &ibis_formats::Source) -> Result<Vec<(String, String)>, ibis_formats::ibis_ooxml::Error> {
    use ibis_formats::ibis_ooxml::{Error, package::Package, xml};
    let bytes = source.save(source.baseline(), Default::default()).map_err(|e| Error::new(e.to_string()))?;
    let package = Package::open(bytes)?;
    let none = || Error::new("the workbook's sheets are not found");
    let book = package.relationships("")?.iter().find(|r| r.kind.ends_with("/officeDocument")).and_then(|r| r.target_part("")).ok_or_else(none)?;
    let relationships = package.relationships(&book)?;
    let doc = package.xml(&book)?;
    let sheets = doc.root_element().and_then(|root| doc.child(root, "sheets")).ok_or_else(none)?;
    let sheet = |node| {
        let id = doc.attributes(node).iter().find(|a| a.name.ends_with(":id")).map(|a| a.value.as_str()).ok_or_else(none)?;
        let part = relationships.iter().find(|r| r.id == id).and_then(|r| r.target_part(&book)).ok_or_else(none)?;
        let bytes = package.read(&part)?;
        let code = xml::start_tag_attr(&xml::decode_lossy(&bytes), "sheetPr", "codeName").unwrap_or_default().to_owned();
        Ok((doc.attr(node, "name").unwrap_or_default().to_owned(), code))
    };
    doc.children_named(sheets, "sheet").map(sheet).collect()
}

/// The stored cells of the sheets a batch of a macro's edits is for, as far as the batch has come: what a `ClearCells` in it clears.
#[derive(Default)]
struct StoredCells(HashMap<SlideId, Vec<(u32, u32)>>);

impl StoredCells {
    fn of(pres: &Presentation) -> Self {
        let cells = |slide: &Slide| {
            slide.shapes.iter().find_map(|sh| match &sh.kind {
                ShapeKind::Sheet(sheet) => Some(sheet.cells.iter().map(|c| (c.row, c.column)).collect()),
                _ => None,
            })
        };
        Self(pres.slides.iter().filter_map(|slide| Some((slide.id, cells(slide)?))).collect())
    }

    fn add(&mut self, sheet: SlideId, row: u32, column: u32) {
        self.0.entry(sheet).or_default().push((row, column));
    }

    /// Rows or columns put in (`insert`) or taken out at `at`: the cells after them move.
    fn shift(&mut self, sheet: SlideId, axis: Axis, insert: bool, at: u32, count: u32) {
        let Some(cells) = self.0.get_mut(&sheet) else { return };
        cells.retain_mut(|(row, column)| {
            let place = if matches!(axis, Axis::Rows) { row } else { column };
            if *place < at {
                return true;
            }
            if insert {
                *place = place.saturating_add(count);
                return true;
            }
            let kept = *place - at >= count;
            if kept {
                *place -= count;
            }
            kept
        });
    }

    /// The cells within `range`, each once and in order; they are no longer among the stored ones.
    fn take(&mut self, sheet: SlideId, range: &CellRange) -> Vec<(u32, u32)> {
        let Some(cells) = self.0.get_mut(&sheet) else { return Vec::new() };
        let mut taken = Vec::new();
        cells.retain(|&(row, column)| {
            let inside = (range.first_row..=range.last_row).contains(&row) && (range.first_column..=range.last_column).contains(&column);
            if inside {
                taken.push((row, column));
            }
            !inside
        });
        taken.sort_unstable();
        taken.dedup();
        taken
    }
}

/// Build the JSON `WorkbookSnapshot` consumed by `ibis-vba-runtime` from `BaseEditor`.
pub fn snapshot_from_editor(editor: &BaseEditor) -> Json {
    let pres = editor.presentation();
    let active_sheet_idx = sheet_of_slide(pres, editor.current_slide)
        .map(|(place, _)| place)
        .or_else(|| pres.slides.iter().position(|s| s.id == editor.current_slide))
        .unwrap_or(0);

    let (sel_r1, sel_c1, sel_r2, sel_c2) = editor
        .sheet_state()
        .map(|st| {
            let (ac, ar) = st
                .cells
                .get(&editor.current_slide)
                .copied()
                .unwrap_or((0, 0));
            let (ec, er) = st
                .cell_ends
                .get(&editor.current_slide)
                .copied()
                .unwrap_or((ac, ar));
            (ar.min(er), ac.min(ec), ar.max(er), ac.max(ec))
        })
        .unwrap_or((0, 0, 0, 0));

    let wb_name = editor_path(editor)
        .and_then(Path::file_name)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Book1.xlsx".to_owned());

    let wb_path = editor_path(editor).map(|p| p.to_string_lossy().into_owned());

    let shown = |slide: SlideId| {
        pres.slides.iter().find(|s| s.id == slide)?.shapes.iter().find_map(|sh| match &sh.kind {
            ShapeKind::Sheet(sheet) => Some(sheet.as_ref()),
            _ => None,
        })
    };
    let codes = code_names(editor);
    let code = |place: usize| match &codes {
        CodeNames::ByPlace => format!("Sheet{}", place + 1),
        CodeNames::Of(names) => names[place].clone(),
        CodeNames::Unknown(_) => String::new(),
    };
    // Every sheet in the workbook's order, the hidden ones too, so that a number is the same sheet as in Excel (#252).
    let sheets_json: Vec<Json> = match pres.workbook.as_deref() {
        Some(wb) => {
            let one = |(place, s): (usize, &WorkbookSheet)| {
                let visible = match s.state {
                    SheetState::Visible => -1,
                    SheetState::Hidden => 0,
                    SheetState::VeryHidden => 2,
                };
                let mut json = match s.slide.and_then(shown).or(s.hidden.as_deref()) {
                    Some(sheet) => snapshot_sheet(&s.name, sheet),
                    None => json!({ "name": s.name, "unread": true }),
                };
                json["code_name"] = code(place).into();
                json["visible"] = visible.into();
                json["other"] = s.other.into();
                json
            };
            wb.sheets.iter().enumerate().map(one).collect()
        }
        None => {
            let one = |(idx, slide): (usize, &Slide)| {
                let name = format!("Sheet{}", idx + 1);
                let mut json = shown(slide.id).map_or_else(|| json!({ "name": name }), |sheet| snapshot_sheet(&name, sheet));
                json["code_name"] = name.into();
                json
            };
            pres.slides.iter().enumerate().map(one).collect()
        }
    };

    let defined_names: Vec<Json> = pres
        .workbook
        .as_deref()
        .map(|wb| {
            wb.names
                .iter()
                .map(|dn| {
                    let scope_sheet = dn.sheet.and_then(|si| {
                        wb.sheets.get(si).map(|s| s.name.clone())
                    });
                    // A defined name's formula is the workbook's, not a cell's: 数式を表示しない does not hide it (Excel's 名前の管理 shows it on a protected sheet).
                    let refers_to = dn.formula.trim_start_matches('=');
                    json!({
                        "name": dn.name,
                        "refers_to": format!("={refers_to}"),
                        "scope_sheet": scope_sheet,
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    json!({
        "name": wb_name,
        "path": wb_path,
        "read_only": editor.read_only,
        "active_sheet": active_sheet_idx,
        "selection": [sel_r1, sel_c1, sel_r2, sel_c2],
        "sheets": sheets_json,
        "applied_by_editor": true,
        "code_names_unknown": matches!(codes, CodeNames::Unknown(_)),
        "file_code_names": match &codes {
            CodeNames::Of(names) | CodeNames::Unknown(names) => names.iter().filter(|n| !n.is_empty()).collect::<Vec<_>>(),
            CodeNames::ByPlace => Vec::new(),
        },
        "defined_names": defined_names,
        // The font of a cell that names none (#252 `Range.Text` measures in it).
        "standard_font": pres.workbook.as_deref().and_then(|wb| wb.default_style.as_ref()).and_then(|st| st.font.clone()),
        "standard_font_size": pres.workbook.as_deref().and_then(|wb| wb.default_style.as_ref()).map(|st| f64::from(st.font_size) / 100.0),
        // The font of a new workbook in the UI's language (Excel's Application.StandardFont): a book a macro opens from a text file is in it.
        "application_standard_font": ibis_formats::LocaleDefaults::for_locale(crate::shell::i18n::language().code()).xlsx_font,
        "application_standard_font_size": f64::from(ibis_formats::LocaleDefaults::for_locale(crate::shell::i18n::language().code()).xlsx_size_pt),
    })
}

fn snapshot_sheet(name: &str, sheet: &Sheet) -> Json {
    let mut comments_by_pos: HashMap<(u32, u32), String> = HashMap::new();
    for c in &sheet.comments {
        comments_by_pos.insert((c.row, c.column), c.text.clone());
    }
    let mut threaded_by_pos: HashMap<(u32, u32), String> = HashMap::new();
    for tc in &sheet.threads {
        let text = tc
            .posts
            .first()
            .map(|m| m.text.clone())
            .unwrap_or_default();
        threaded_by_pos.insert((tc.row, tc.column), text);
    }

    // The cells an array formula's result fills beside its own (a blocked one, `#SPILL!`, fills none).
    let mut spilled: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    for (&(row, column), area) in &sheet.spills {
        if sheet.cell(row, column).is_some_and(|c| c.value == CellValue::Error(CellError::Spill)) {
            continue;
        }
        for r in area.first_row..=area.last_row {
            spilled.extend((area.first_column..=area.last_column).map(|c| (r, c)).filter(|at| *at != (row, column)));
        }
    }
    // limit-ok: bounded by already-open sheet's stored cell count
    let mut cells_json = Vec::with_capacity(sheet.cells.len());
    for cell in sheet.cells.iter() {
        let style = sheet.styles.get(cell.style as usize);
        let value_json = cell_value_to_json(&cell.value);
        // A hidden formula (数式を表示しない on a protected sheet) does not go to the macro: it reads the value only (#275, `Sheet::visible_formula`).
        let formula = sheet.visible_formula(cell).map(|f| format!("={}", f.trim_start_matches('=')));
        let locked = style.map_or(true, |st| !st.unlocked);
        let font_color = style.map(|st| rgb_to_u32(st.color));
        let fill_color = style.and_then(|st| st.fill).map(rgb_to_u32);
        let font_size = style.map(|st| st.font_size as f64 / 100.0);
        let number_format = style
            .map(|st| st.number_format.clone())
            .filter(|s| !s.is_empty());

        cells_json.push(json!({
            "row": cell.row,
            "col": cell.column,
            "value": value_json,
            "formula": formula,
            // A formula the macro is not shown, or a cell another's array fills: no constant to sort or replace.
            "formula_hidden": formula.is_none() && (cell.formula.is_some() || spilled.contains(&(cell.row, cell.column))),
            "number_format": number_format,
            "bold": style.map(|st| st.bold),
            "italic": style.map(|st| st.italic),
            "font_name": style.and_then(|st| st.font.clone()),
            "font_size": font_size,
            "font_color": font_color,
            "fill_color": fill_color,
            "locked": locked,
            "comment": comments_by_pos.get(&(cell.row, cell.column)),
            "threaded_comment": threaded_by_pos.get(&(cell.row, cell.column)),
        }));
    }

    let merged: Vec<[u32; 4]> = sheet
        .merges
        .iter()
        .map(|m| [m.first_row, m.first_column, m.last_row, m.last_column])
        .collect();

    let hidden_rows: Vec<u32> = sheet
        .rows
        .iter()
        .enumerate()
        .filter_map(|(r, h)| (*h == 0).then_some(r as u32))
        .collect();
    let hidden_cols: Vec<u32> = sheet
        .columns
        .iter()
        .enumerate()
        .filter_map(|(c, w)| (*w == 0).then_some(c as u32))
        .collect();

    let tables: Vec<Json> = sheet
        .tables
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "r1": t.range.first_row,
                "c1": t.range.first_column,
                "r2": t.range.last_row,
                "c2": t.range.last_column,
                "has_headers": t.header_rows > 0,
                "show_totals": t.totals_rows > 0,
            })
        })
        .collect();

    let auto_filter = sheet.auto_filter.as_ref().map(|af| {
        [
            af.range.first_row,
            af.range.first_column,
            af.range.last_row,
            af.range.last_column,
        ]
    });

    json!({
        "name": name,
        "protected": sheet.protection.is_some(),
        "cells": cells_json,
        "merged": merged,
        "tables": tables,
        "auto_filter": auto_filter,
        "hidden_rows": hidden_rows,
        "hidden_cols": hidden_cols,
        // The columns' widths in points (#252 `Range.Text`).
        "column_widths_pt": sheet.columns.iter().map(|w| *w as f64 / 12_700.0).collect::<Vec<f64>>(),
        "default_column_width_pt": (sheet.default_column > 0).then(|| sheet.default_column as f64 / 12_700.0),
    })
}

fn cell_value_to_json(v: &CellValue) -> Json {
    match v {
        CellValue::Empty => json!({ "k": "Empty" }),
        CellValue::Number(n) => json!({ "k": "Number", "v": n }),
        CellValue::Text(s) => json!({ "k": "Text", "v": s }),
        CellValue::Bool(b) => json!({ "k": "Bool", "v": b }),
        CellValue::Error(e) => json!({ "k": "Error", "v": cell_error_str(*e) }),
    }
}

fn json_to_cell_value(v: &Json) -> CellValue {
    match v.get("k").and_then(Json::as_str).unwrap_or("Empty") {
        "Number" => CellValue::Number(v.get("v").and_then(Json::as_f64).unwrap_or(0.0)),
        "Text" => CellValue::Text(v.get("v").and_then(Json::as_str).unwrap_or("").to_owned()),
        "Bool" => CellValue::Bool(v.get("v").and_then(Json::as_bool).unwrap_or(false)),
        "Error" => CellValue::Error(parse_cell_error(v.get("v").and_then(Json::as_str).unwrap_or("#VALUE!"))),
        _ => CellValue::Empty,
    }
}

fn cell_error_str(e: CellError) -> &'static str {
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
        _ => "#VALUE!",
    }
}

fn parse_cell_error(s: &str) -> CellError {
    match s {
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

fn rgb_to_u32(rgb: Rgb) -> u32 {
    ((rgb.r() as u32) << 16) | ((rgb.g() as u32) << 8) | (rgb.b() as u32)
}

fn u32_to_rgb(v: u32) -> Rgb {
    Rgb::from_rgb(((v >> 16) & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, (v & 0xFF) as u8)
}

/// The scope of the name a mutation sets or deletes: the place of its sheet, `Some(None)` for the workbook. `None`: a sheet the macro has deleted, whose
/// names went with it (the workbook's name of the same name is another one).
fn name_scope(item: &Json, sheets: &[String]) -> Option<Option<usize>> {
    match item.get("scope_sheet").and_then(Json::as_str) {
        Some(sheet) => sheets.iter().position(|s| s.eq_ignore_ascii_case(sheet)).map(Some),
        None => Some(None),
    }
}

/// Translate the JSON mutation array returned by `ibis_vba.dll` into ONE `Vec<Command>` and apply
/// it atomically via `editor.document.execute(commands)` (guaranteeing exact 1-step Undo, T15).
pub fn apply_mutations_atomic(
    editor: &mut BaseEditor,
    mutations_json: &[u8],
    cx: &mut Context<BaseEditor>,
) -> Result<usize, String> {
    let items: Vec<Json> = serde_json::from_slice(mutations_json)
        .map_err(|e| format!("invalid host mutation batch JSON: {e}"))?;
    if items.is_empty() {
        return Ok(0);
    }

    // Build a live sheet-name -> SlideId lookup table, pre-allocating SlideId/ShapeId for newly
    // added sheets so subsequent cell edits targeting a newly added sheet succeed in the same
    // single Undo transaction!
    let pres = editor.presentation();
    let mut sheet_ids: HashMap<String, SlideId> = HashMap::new();
    // Every sheet's name (the hidden ones' too) in the workbook's order: a name's scope is a place in it.
    let mut scopes: Vec<String> = pres.workbook.as_deref().map(|wb| wb.sheets.iter().map(|s| s.name.clone()).collect()).unwrap_or_default();
    for (idx, slide) in pres.slides.iter().enumerate() {
        let (_, name) = sheet_place_and_name(pres, idx, slide.id);
        sheet_ids.insert(name.to_ascii_lowercase(), slide.id);
    }
    let mut next_id = pres.next_free_id();
    // (Followed only where something is cleared.)
    let mut stored = items.iter().any(|i| i.get("op").and_then(Json::as_str) == Some("ClearCells")).then(|| StoredCells::of(pres));
    let mut commands: Vec<Command> = Vec::new();
    let mut pending_edits: Option<(SlideId, Vec<CellEdit>)> = None;

    let flush_edits = |pending: &mut Option<(SlideId, Vec<CellEdit>)>, cmds: &mut Vec<Command>| {
        if let Some((sheet, edits)) = pending.take() {
            if !edits.is_empty() {
                cmds.push(Command::Sheet(SheetCommand::SetCells { sheet, edits }));
            }
        }
    };

    // Nothing is applied when one of the edits cannot be (the commands are executed at the end, together).
    let resolve_sheet = |name: &str, ids: &HashMap<String, SlideId>| -> Result<SlideId, String> {
        let id = ids.get(&name.to_ascii_lowercase()).copied();
        id.ok_or_else(|| format!("The sheet '{name}' is hidden or is not a worksheet: a macro cannot change it yet"))
    };

    let mut applied = 0usize;
    for item in &items {
        let op = item.get("op").and_then(Json::as_str).unwrap_or("");
        match op {
            "SetCellValue" => {
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let row = item.get("row").and_then(Json::as_u64).unwrap_or(0) as u32;
                let col = item.get("col").and_then(Json::as_u64).unwrap_or(0) as u32;
                let val = item.get("value").map(json_to_cell_value).unwrap_or(CellValue::Empty);
                let input = if matches!(val, CellValue::Empty) {
                    CellInput::Clear
                } else {
                    CellInput::Value(val)
                };
                if pending_edits.as_ref().is_some_and(|(s, _)| *s != sid) {
                    flush_edits(&mut pending_edits, &mut commands);
                }
                pending_edits
                    .get_or_insert_with(|| (sid, Vec::new()))
                    .1
                    .push(CellEdit { row, column: col, input });
                if let Some(stored) = &mut stored {
                    stored.add(sid, row, col);
                }
                applied += 1;
            }
            "SetCellFormula" => {
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let row = item.get("row").and_then(Json::as_u64).unwrap_or(0) as u32;
                let col = item.get("col").and_then(Json::as_u64).unwrap_or(0) as u32;
                let formula = item
                    .get("formula")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .trim_start_matches('=')
                    .to_owned();
                if pending_edits.as_ref().is_some_and(|(s, _)| *s != sid) {
                    flush_edits(&mut pending_edits, &mut commands);
                }
                pending_edits
                    .get_or_insert_with(|| (sid, Vec::new()))
                    .1
                    .push(CellEdit {
                        row,
                        column: col,
                        input: CellInput::Formula(formula),
                    });
                if let Some(stored) = &mut stored {
                    stored.add(sid, row, col);
                }
                applied += 1;
            }
            "SetCellStyle" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let row = item.get("row").and_then(Json::as_u64).unwrap_or(0) as u32;
                let col = item.get("col").and_then(Json::as_u64).unwrap_or(0) as u32;
                let range = CellRange {
                    first_row: row,
                    first_column: col,
                    last_row: row,
                    last_column: col,
                };
                if let Some(b) = item.get("bold").and_then(Json::as_bool) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::Bold(b),
                    }));
                }
                if let Some(b) = item.get("italic").and_then(Json::as_bool) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::Italic(b),
                    }));
                }
                if let Some(fname) = item.get("font_name").and_then(Json::as_str) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::Font(Some(fname.to_owned())),
                    }));
                }
                if let Some(sz) = item.get("font_size").and_then(Json::as_f64)
                    && sz.is_finite()
                    && sz > 0.0
                {
                    let centipoints = (sz * 100.0).round().clamp(100.0, 40900.0) as u32;
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::FontSize(centipoints),
                    }));
                }
                if let Some(fc) = item.get("font_color").and_then(Json::as_u64) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::Color(u32_to_rgb(fc as u32)),
                    }));
                }
                if let Some(fill) = item.get("fill_color").and_then(Json::as_u64) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::Fill(Some(u32_to_rgb(fill as u32))),
                    }));
                }
                if let Some(nf) = item.get("number_format").and_then(Json::as_str) {
                    commands.push(Command::Sheet(SheetCommand::SetFormat {
                        sheet: sid,
                        ranges: vec![range],
                        change: StyleChange::NumberFormat(nf.to_owned()),
                    }));
                }
                if let Some(bs) = item.get("border_style").and_then(Json::as_i64) {
                    let border = if bs == -4142 {
                        None
                    } else {
                        Some(Border {
                            line: BorderLine::Thin,
                            color: Rgb::BLACK,
                        })
                    };
                    for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
                        commands.push(Command::Sheet(SheetCommand::SetFormat {
                            sheet: sid,
                            ranges: vec![range],
                            change: StyleChange::Border(edge, border),
                        }));
                    }
                }
                applied += 1;
            }
            "ClearCells" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let r1 = item.get("r1").and_then(Json::as_u64).unwrap_or(0) as u32;
                let c1 = item.get("c1").and_then(Json::as_u64).unwrap_or(0) as u32;
                let r2 = item.get("r2").and_then(Json::as_u64).unwrap_or(r1 as u64) as u32;
                let c2 = item.get("c2").and_then(Json::as_u64).unwrap_or(c1 as u64) as u32;
                let contents = item.get("contents").and_then(Json::as_bool).unwrap_or(true);
                let formats = item.get("formats").and_then(Json::as_bool).unwrap_or(false);
                let range = CellRange { first_row: r1, first_column: c1, last_row: r2, last_column: c2 };
                if contents && let Some(stored) = &mut stored {
                    // Whole columns are cleared to their last cell, and nothing is done to the cells that are not there.
                    let edits: Vec<CellEdit> = stored.take(sid, &range).into_iter().map(|(row, column)| CellEdit { row, column, input: CellInput::Clear }).collect();
                    if !edits.is_empty() {
                        commands.push(Command::Sheet(SheetCommand::SetCells { sheet: sid, edits }));
                    }
                }
                if formats {
                    commands.push(Command::Sheet(SheetCommand::ClearFormats {
                        sheet: sid,
                        ranges: vec![range],
                    }));
                }
                applied += 1;
            }
            "AddSheet" => {
                flush_edits(&mut pending_edits, &mut commands);
                let name = item.get("name").and_then(Json::as_str).unwrap_or("Sheet").to_owned();
                let new_slide = SlideId(next_id);
                next_id += 1;
                let new_shape = ShapeId(next_id);
                next_id += 1;
                // Before or after the sheet it names, else after the last of the workbook's sheets, the hidden ones too.
                let place = |key: &str| {
                    let Some(of) = item.get(key).and_then(Json::as_str) else { return Ok(None) };
                    let at = scopes.iter().position(|s| s.eq_ignore_ascii_case(of));
                    at.map(Some).ok_or_else(|| format!("There is no sheet '{of}' to add a sheet beside"))
                };
                let index = match (place("before")?, place("after")?) {
                    (Some(at), _) => at,
                    (None, Some(at)) => at + 1,
                    (None, None) => scopes.len(),
                };
                sheet_ids.insert(name.to_ascii_lowercase(), new_slide);
                scopes.insert(index, name.clone());
                commands.push(Command::Sheet(SheetCommand::AddSheet {
                    index,
                    name,
                    sheet: new_slide,
                    shape: new_shape,
                }));
                applied += 1;
            }
            "RenameSheet" => {
                flush_edits(&mut pending_edits, &mut commands);
                let old_name = item.get("old_name").and_then(Json::as_str).unwrap_or("");
                let new_name = item.get("new_name").and_then(Json::as_str).unwrap_or("").to_owned();
                let sid = resolve_sheet(old_name, &sheet_ids)?;
                sheet_ids.remove(&old_name.to_ascii_lowercase());
                scopes.iter_mut().filter(|s| s.eq_ignore_ascii_case(old_name)).for_each(|s| s.clone_from(&new_name));
                sheet_ids.insert(new_name.to_ascii_lowercase(), sid);
                commands.push(Command::Sheet(SheetCommand::RenameSheet { sheet: sid, name: new_name }));
                applied += 1;
            }
            "DeleteSheet" => {
                flush_edits(&mut pending_edits, &mut commands);
                let name = item.get("name").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(name, &sheet_ids)?;
                sheet_ids.remove(&name.to_ascii_lowercase());
                scopes.retain(|s| !s.eq_ignore_ascii_case(name));
                commands.push(Command::Sheet(SheetCommand::DeleteSheet { sheet: sid }));
                applied += 1;
            }
            "InsertRows" | "DeleteRows" | "InsertCols" | "DeleteCols" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let is_row = op.ends_with("Rows");
                let is_insert = op.starts_with("Insert");
                let at = item
                    .get(if is_row { "row" } else { "col" })
                    .and_then(Json::as_u64)
                    .unwrap_or(0) as u32;
                let count = item.get("count").and_then(Json::as_u64).unwrap_or(1) as u32;
                let axis = if is_row { Axis::Rows } else { Axis::Columns };
                if let Some(stored) = &mut stored {
                    stored.shift(sid, axis, is_insert, at, count);
                }
                commands.push(Command::Sheet(if is_insert {
                    SheetCommand::Insert { sheet: sid, axis, at, count }
                } else {
                    SheetCommand::Delete { sheet: sid, axis, at, count }
                }));
                applied += 1;
            }
            "MergeCells" | "UnmergeCells" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let range = CellRange {
                    first_row: item.get("r1").and_then(Json::as_u64).unwrap_or(0) as u32,
                    first_column: item.get("c1").and_then(Json::as_u64).unwrap_or(0) as u32,
                    last_row: item.get("r2").and_then(Json::as_u64).unwrap_or(0) as u32,
                    last_column: item.get("c2").and_then(Json::as_u64).unwrap_or(0) as u32,
                };
                commands.push(Command::Sheet(if op == "MergeCells" {
                    SheetCommand::Merge { sheet: sid, range, center: false }
                } else {
                    SheetCommand::Unmerge { sheet: sid, range }
                }));
                applied += 1;
            }
            "SetRowHidden" | "SetColHidden" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let is_row = op == "SetRowHidden";
                let idx = item
                    .get(if is_row { "row" } else { "col" })
                    .and_then(Json::as_u64)
                    .unwrap_or(0) as u32;
                let hidden = item.get("hidden").and_then(Json::as_bool).unwrap_or(false);
                commands.push(Command::Sheet(SheetCommand::SetHidden {
                    sheet: sid,
                    axis: if is_row { Axis::Rows } else { Axis::Columns },
                    first: idx,
                    last: idx,
                    hidden,
                }));
                applied += 1;
            }
            "SetSheetProtected" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let protected = item.get("protected").and_then(Json::as_bool).unwrap_or(false);
                commands.push(Command::Sheet(SheetCommand::SetProtection {
                    sheet: sid,
                    protection: protected.then(SheetProtection::default),
                }));
                applied += 1;
            }
            "SetDefinedName" => {
                flush_edits(&mut pending_edits, &mut commands);
                let name = item.get("name").and_then(Json::as_str).unwrap_or("").to_owned();
                let refers = item
                    .get("refers_to")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .trim_start_matches('=')
                    .to_owned();
                let Some(sheet) = name_scope(item, &scopes) else { continue };
                commands.push(Command::Sheet(SheetCommand::SetName {
                    name,
                    sheet,
                    formula: Some(refers),
                }));
                applied += 1;
            }
            "DeleteDefinedName" => {
                flush_edits(&mut pending_edits, &mut commands);
                let name = item.get("name").and_then(Json::as_str).unwrap_or("").to_owned();
                let Some(sheet) = name_scope(item, &scopes) else { continue };
                commands.push(Command::Sheet(SheetCommand::SetName {
                    name,
                    sheet,
                    formula: None,
                }));
                applied += 1;
            }
            "SetComment" => {
                flush_edits(&mut pending_edits, &mut commands);
                let sname = item.get("sheet").and_then(Json::as_str).unwrap_or("");
                let sid = resolve_sheet(sname, &sheet_ids)?;
                let row = item.get("row").and_then(Json::as_u64).unwrap_or(0) as u32;
                let col = item.get("col").and_then(Json::as_u64).unwrap_or(0) as u32;
                let threaded = item.get("threaded").and_then(Json::as_bool).unwrap_or(false);
                let text = item.get("text").and_then(Json::as_str).map(str::to_owned);
                if threaded {
                    return Err("Changing a threaded comment is not supported yet by a macro".to_owned());
                }
                {
                    commands.push(Command::Sheet(SheetCommand::SetComment {
                        sheet: sid,
                        row,
                        column: col,
                        comment: text.map(|t| SheetComment {
                            row,
                            column: col,
                            author: "VBA".to_owned(),
                            text: t,
                            runs: Vec::new(),
                            rect: None,
                        }),
                    }));
                    applied += 1;
                }
            }
            // Which sheet is shown is not changed yet; nothing in the workbook is lost by that.
            "SetActiveSheet" => {}
            _ => return Err(format!("The macro's operation '{op}' cannot be applied to the workbook yet")),
        }
    }

    flush_edits(&mut pending_edits, &mut commands);
    if commands.is_empty() {
        return Ok(applied);
    }

    editor
        .document
        .execute(commands)
        .map_err(|e| format!("failed to execute VBA workbook transaction: {e}"))?;
    cx.notify();
    Ok(applied)
}

struct BridgeCallbackState {
    snapshot_bytes: Vec<u8>,
    pending_batch: Option<Vec<u8>>,
    external_adodb_requested: Option<String>,
}

extern "C" fn host_free_buf(buf: IbisVbaBuf) {
    if !buf.ptr.is_null() && buf.cap > 0 {
        // SAFETY: `buf` was created by `vec_into_host_buf` in this process.
        unsafe {
            drop(Vec::from_raw_parts(buf.ptr, buf.len, buf.cap));
        }
    }
}

fn vec_into_host_buf(mut bytes: Vec<u8>) -> IbisVbaBuf {
    if bytes.capacity() == 0 {
        return IbisVbaBuf::empty();
    }
    let ptr = bytes.as_mut_ptr();
    let len = bytes.len();
    let cap = bytes.capacity();
    std::mem::forget(bytes);
    IbisVbaBuf { ptr, len, cap }
}

extern "C" fn host_callback_trampoline(
    user_data: *mut c_void,
    op: u32,
    req_ptr: *const u8,
    req_len: usize,
    resp_out: *mut IbisVbaBuf,
) -> i32 {
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if user_data.is_null() {
            return (IBIS_VBA_ERR_HOST, b"null host bridge state".to_vec());
        }
        // SAFETY: `user_data` points to `BridgeCallbackState` alive for the entire DLL call.
        let state = unsafe { &mut *(user_data as *mut BridgeCallbackState) };
        let req = if req_ptr.is_null() || req_len == 0 {
            &[]
        } else {
            // SAFETY: DLL passes a valid readable slice for `req_len` bytes.
            unsafe { std::slice::from_raw_parts(req_ptr, req_len) }
        };
        match op {
            HOST_OP_GET_WORKBOOK_SNAPSHOT => (IBIS_VBA_OK, state.snapshot_bytes.clone()),
            HOST_OP_APPLY_BATCH => {
                state.pending_batch = Some(req.to_vec());
                (IBIS_VBA_OK, Vec::new())
            }
            HOST_OP_REQUEST_EXTERNAL_ADODB => {
                state.external_adodb_requested =
                    Some(String::from_utf8_lossy(req).into_owned());
                (IBIS_VBA_OK, Vec::new())
            }
            HOST_OP_MEASURE_TEXT => match measure_text(req) {
                Some(answer) => (IBIS_VBA_OK, answer),
                None => (IBIS_VBA_ERR_HOST, b"bad measure request".to_vec()),
            },
            _ => (IBIS_VBA_ERR_HOST, b"unsupported host callback op".to_vec()),
        }
    }));
    match res {
        Ok((status, bytes)) => {
            if !resp_out.is_null() {
                // SAFETY: caller passes a valid writable `resp_out` pointer.
                unsafe {
                    *resp_out = vec_into_host_buf(bytes);
                }
            }
            status
        }
        Err(_) => IBIS_VBA_ERR_HOST,
    }
}

/// `HOST_OP_MEASURE_TEXT` (#252 `Range.Text`): the widths of the texts in the font, and the padding of a cell in its column, in pixels of a
/// 96 dpi screen at 100 % (what the sheet's screen fits a cell's text in, `sheet_view.rs`: ECMA-376's padding from the font's widest digit).
fn measure_text(req: &[u8]) -> Option<Vec<u8>> {
    let req: Json = serde_json::from_slice(req).ok()?;
    let font = req.get("font")?.as_str()?;
    let size = req.get("size")?.as_f64()?;
    let bold = req.get("bold").and_then(Json::as_bool).unwrap_or(false);
    let widths: Vec<f64> = req
        .get("texts")?
        .as_array()?
        .iter()
        .map(|t| {
            let t = t.as_str().unwrap_or("");
            ibis_formats::font_digit::text_width_at(font, size, bold, t, 96.0)
                .map(f64::from)
                .or_else(|| ibis_formats::font_digit::text_width_pt(font, size, bold, t).map(|pt| pt * 96.0 / 72.0))
                .unwrap_or_else(|| t.chars().count() as f64 * f64::from(ibis_formats::font_digit::digit_px(font, size, 96.0)))
        })
        .collect();
    // The padding is the cell's font's (as the sheet's screen lays a cell out); the column's characters are counted in the standard font's
    // widest digit (ECMA-376 Part 1 18.3.1.13).
    let padding = ibis_formats::font_digit::column_padding_px(f64::from(ibis_formats::font_digit::digit_px(font, size, 96.0)));
    let standard = req.get("standard_font").and_then(Json::as_str).unwrap_or(font);
    let standard_size = req.get("standard_size").and_then(Json::as_f64).unwrap_or(size);
    let digit = f64::from(ibis_formats::font_digit::digit_px(standard, standard_size, 96.0));
    serde_json::to_vec(&json!({ "widths": widths, "padding": padding, "standard_digit": digit })).ok()
}

/// What the runtime is told of the sandbox (`SandboxConfig` of `ibis-vba-runtime`). The library has no list of the formats: the extensions
/// of the books and of the comma delimited text come from the app's one list (`document_types`, K0189).
pub(crate) fn sandbox_config(workbook_path: Option<String>, read_only: bool, allow_external_adodb: bool) -> Json {
    use ibis_formats::document_types::{DocKind, GROUPS, is_csv, is_text_table};
    let workbooks = || GROUPS.iter().flat_map(|g| g.entries.iter()).filter(|e| e.kind == DocKind::Workbook).map(|e| e.extension);
    json!({
        "workbook_path": workbook_path,
        "read_only": read_only,
        "allow_external_adodb": allow_external_adodb,
        "book_extensions": workbooks().filter(|e| !is_text_table(e)).collect::<Vec<_>>(),
        "comma_extensions": workbooks().filter(|e| is_csv(e)).collect::<Vec<_>>(),
    })
}

/// Whether the workbook has macros that the user has not enabled: none of it is run then, by whatever way it is asked for, as in Excel. (A book without a project has only what is written
/// in it now, which is the user's own.)
pub fn macros_are_disabled(editor: &BaseEditor) -> bool {
    editor.source.as_deref().is_some_and(|src| src.has_vba_project()) && !editor.sheet_state().is_some_and(|st| st.vba_macros_enabled)
}

/// What is said when a macro of such a workbook is to be run.
pub(crate) fn disabled_message() -> String {
    crate::shell::i18n::format("xlsx.vba.macros-disabled", &[("enable", &crate::shell::i18n::text("xlsx.infobar.vba.enable"))])
}

/// Execute VBA modules (`modules_json`: `LoadModulesRequest` OR `vba_project_bin`: raw CFB bytes)
/// against `BaseEditor` through `rt`, committing any mutations in ONE single Undo step (`T15`).
pub fn run_macro_in_editor(
    editor: &mut BaseEditor,
    rt: &VbaRuntime,
    vba_project_bin: Option<&[u8]>,
    modules_json: Option<&Json>,
    mode: &str,
    proc_name: &str,
    cx: &mut Context<BaseEditor>,
) -> Result<VbaMacroRunOutcome, VbaRunError> {
    if macros_are_disabled(editor) {
        return Err(VbaRunError::Disabled);
    }
    // T32: If a cell is currently being edited (including pending IME text), commit it safely first.
    if editor.sheet_state().is_some_and(|st| st.cell_edit.is_some()) {
        editor.commit_cell_edit(cx);
    }

    let snapshot = snapshot_from_editor(editor);
    let snapshot_bytes = serde_json::to_vec(&snapshot)
        .map_err(|e| VbaRunError::Apply(format!("serialize snapshot: {e}")))?;

    let mut cb_state = BridgeCallbackState {
        snapshot_bytes,
        pending_batch: None,
        external_adodb_requested: None,
    };

    let vtable = IbisVbaHostVtable {
        user_data: (&mut cb_state as *mut BridgeCallbackState).cast::<c_void>(),
        host_call: Some(host_callback_trampoline),
        free_host_buf: Some(host_free_buf),
    };

    let mut session = rt.new_session_with_host(vtable).map_err(VbaRunError::Call)?;

    let sandbox_cfg = sandbox_config(
        // Absolute: the sandbox refuses a relative workbook path (a book opened from the command line by a relative name, #252).
        editor_path(editor).map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().into_owned()),
        editor.read_only,
        editor.sheet_state().is_some_and(|st| st.vba_external_adodb_approved),
    );
    session
        .set_sandbox_config_json(&sandbox_cfg)
        .map_err(VbaRunError::Call)?;

    if let Some(bin) = vba_project_bin {
        session.load_vba_project(bin).map_err(VbaRunError::Call)?;
    } else if let Some(mods) = modules_json {
        session.load_modules_json(mods).map_err(VbaRunError::Call)?;
    } else {
        return Err(VbaRunError::NoVbaProject);
    }

    let req = json!({
        "mode": mode,
        "proc_name": proc_name,
        "return_snapshot": false,
    });
    let call_res = session.run_workbook_macro_json(&req);

    // Drop session before touching `cb_state` or `editor`.
    drop(session);

    if let Some(conn) = cb_state.external_adodb_requested.clone() {
        if let Some(st) = editor.sheet_state_mut() {
            st.vba_external_adodb_pending = Some(conn);
        }
        cx.notify();
    }

    let result_json = call_res.map_err(VbaRunError::Call)?;

    let mutations_applied = if let Some(batch) = cb_state.pending_batch {
        apply_mutations_atomic(editor, &batch, cx).map_err(VbaRunError::Apply)?
    } else {
        0
    };

    let value_text = result_json
        .get("value_text")
        .and_then(Json::as_str)
        .unwrap_or("")
        .to_owned();
    let immediate_output = result_json
        .get("immediate_output")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let auto_macros_run = result_json
        .get("auto_macros_run")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let external_adodb_blocked = result_json
        .get("external_adodb_blocked")
        .and_then(Json::as_str)
        .map(str::to_owned)
        .or(cb_state.external_adodb_requested);

    Ok(VbaMacroRunOutcome {
        value_text,
        immediate_output,
        mutations_applied,
        auto_macros_run,
        external_adodb_blocked,
    })
}

/// Enable VBA macros on the currently open workbook (triggered explicitly by clicking the InfoBar
/// "マクロを有効にする" button, `T18`). Loads `ibis_vba.dll` on demand, persists trust in
/// `vba-trust-v1/` when opened from an absolute disk path (`T19` / D5), and runs `Workbook_Open` /
/// `Auto_Open` once.
pub fn enable_workbook_macros(
    editor: &mut BaseEditor,
    dll_override: Option<&Path>,
    cx: &mut Context<BaseEditor>,
) -> Result<VbaMacroRunOutcome, VbaRunError> {
    let vba_bytes = editor
        .source
        .as_deref()
        .and_then(|src| src.vba_project_bytes().ok().flatten());

    let loaded_owned;
    let rt: &VbaRuntime = match dll_override {
        Some(path) => match vba_loader::load_for_editor_or_alert(editor, Some(path), cx) {
            Ok(Some(r)) => {
                loaded_owned = r;
                &loaded_owned
            }
            Ok(None) => return Err(VbaRunError::Load(VbaLoadError::UnsupportedPlatform)),
            Err(err) => return Err(VbaRunError::Load(err)),
        },
        None => match vba_loader::load_default() {
            Ok(r) => r,
            Err(err) => {
                let (title, body) = vba_loader::alert_for_load_error(&err);
                editor.show_alert(title.into(), body.into(), cx);
                return Err(VbaRunError::Load(err));
            }
        },
    };

    if let Some(st) = editor.sheet_state_mut() {
        st.vba_macros_enabled = true;
    }
    editor.infobar_forced.take_if(|kind| *kind == crate::shell::infobar::InfoBarKind::VbaMacrosDisabled);

    // D5 / T19: persist trust for this exact (absolute path, package SHA-256).
    if let (Some(path), Some(source)) = (editor_path(editor), editor.source.as_deref()) {
        let _ = crate::shell::vba_trust::remember(path, source);
    }

    cx.notify();

    let Some(bytes) = vba_bytes else {
        return Ok(VbaMacroRunOutcome {
            value_text: String::new(),
            immediate_output: Vec::new(),
            mutations_applied: 0,
            auto_macros_run: Vec::new(),
            external_adodb_blocked: None,
        });
    };

    run_macro_in_editor(editor, rt, Some(&bytes), None, "auto_open", "", cx)
}

#[cfg(test)]
mod tests {
    use ibis_doc_model::sheet::{CellKind, CellStyle, Sheet, SheetCell, SheetProtection};
    use ibis_doc_model::CellValue;

    /// #275 for the macros (#252): the snapshot a macro reads has a cell's formula, and not a hidden one (数式を表示しない on a protected sheet), whose
    /// value it still has.
    /// K0475: a name of a sheet the macro has deleted is not taken for the workbook's.
    #[test]
    fn the_scope_of_a_name() {
        let sheets = ["Sheet1".to_string(), "Data".to_string()];
        for (item, want) in [
            (serde_json::json!({ "name": "X" }), Some(None)),
            (serde_json::json!({ "name": "X", "scope_sheet": null }), Some(None)),
            (serde_json::json!({ "name": "X", "scope_sheet": "data" }), Some(Some(1))),
            (serde_json::json!({ "name": "X", "scope_sheet": "Gone" }), None),
        ] {
            assert_eq!(super::name_scope(&item, &sheets), want, "{item}");
        }
    }

    /// #252: what a macro's Clear clears follows the edits before it in the batch, and reaches past any number of rows.
    #[test]
    fn the_cells_a_clear_finds_follow_the_batch() {
        use ibis_doc_model::{CellRange, SlideId, sheet_command::Axis};
        let sheet = SlideId(7);
        let column_a = CellRange { first_row: 0, first_column: 0, last_row: 1_048_575, last_column: 0 };
        let mut stored = super::StoredCells::default();
        for row in [9_000, 0, 5, 5] {
            stored.add(sheet, row, 0);
        }
        stored.add(sheet, 3, 300);
        stored.shift(sheet, Axis::Rows, true, 5, 2);
        stored.shift(sheet, Axis::Rows, false, 0, 1);
        assert_eq!(stored.take(sheet, &column_a), [(6, 0), (9_001, 0)]);
        assert!(stored.take(sheet, &column_a).is_empty(), "they are cleared");
        stored.shift(sheet, Axis::Columns, false, 0, 300);
        assert_eq!(stored.take(sheet, &column_a), [(2, 0)]);
        assert!(stored.take(SlideId(8), &column_a).is_empty());
    }

    #[test]
    fn the_snapshot_a_macro_reads_leaves_a_hidden_formula_out() {
        let mut sheet = Sheet::default();
        sheet.styles.push(CellStyle::default());
        sheet.styles.push(CellStyle { formula_hidden: true, ..Default::default() });
        let hiding = (sheet.styles.len() - 1) as u32;
        let cell = |row: u32, style: u32| SheetCell { runs: None, phonetic: None, row, column: 0, value: CellValue::Number(3.0), text: "3".into(), kind: CellKind::Number, formula: Some("SECRET(1)".into()), style };
        sheet.put_cell(0, 0, Some(cell(0, 0)));
        sheet.put_cell(1, 0, Some(cell(1, hiding)));
        let formula_of = |json: &serde_json::Value, row: u64| {
            let cells = json["cells"].as_array().expect("cells");
            let c = cells.iter().find(|c| c["row"].as_u64() == Some(row)).expect("the cell");
            (c["formula"].clone(), c["value"].clone())
        };
        let open = super::snapshot_sheet("S", &sheet);
        assert_eq!(formula_of(&open, 1).0, serde_json::json!("=SECRET(1)"), "without protection the format hides nothing");
        sheet.protection = Some(SheetProtection::default());
        let protected = super::snapshot_sheet("S", &sheet);
        assert_eq!(formula_of(&protected, 0).0, serde_json::json!("=SECRET(1)"), "a formula that is not hidden");
        let (formula, value) = formula_of(&protected, 1);
        assert_eq!(formula, serde_json::Value::Null, "a hidden formula is left out");
        assert_ne!(value, serde_json::Value::Null, "its value is there");
    }
}
