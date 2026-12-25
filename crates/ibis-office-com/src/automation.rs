// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Pure-Rust Excel-compatible Automation object model behind `ibisOffice.Application`
//! (GitHub issue #252 D7).
//!
//! Backed directly by `ibis-doc-model::Document` and `ibis-formats::Source` so every
//! `Workbooks.Add`, `Workbooks.Open`, `Range.Value`/`Formula`, and `Workbook.Save`/`SaveAs`
//! uses ibisOffice's single canonical formula calculator and `.xlsx`/`.xlsm` serializer.
//! Opening `.xlsm` files keeps macros disabled by default (matching R10).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_doc_model::{
    CellEdit, CellInput, CellValue, Command, Document, ShapeId, SheetCommand, SlideId,
};
use ibis_formats::{Kind, SaveOptions, Source};

const MAX_OPEN_WORKBOOKS: usize = 64;
const MAX_RANGE_CELLS: usize = 65_536;
const APP_VERSION: &str = "0.8.14";

/// Dispatch target inside an [`AutomationState`] session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComTarget {
    Application,
    Workbooks,
    Workbook(usize),
    Worksheets(usize),
    Worksheet(usize, usize),
    Range {
        wb_id: usize,
        sheet_idx: usize,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
    },
}

/// Platform-neutral COM automation value (marshaled to/from Win32 `VARIANT` in `com_server.rs`).
#[derive(Clone, Debug, PartialEq)]
pub enum ComValue {
    Empty,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Object(ComTarget),
}

impl ComValue {
    pub fn as_text(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
            Self::Int(n) => n.to_string(),
            Self::Float(n) => {
                if n.fract() == 0.0 && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    n.to_string()
                }
            }
            Self::Str(s) => s.clone(),
            Self::Object(_) => String::new(),
        }
    }

    pub fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            Self::Int(n) => *n != 0,
            Self::Float(n) => *n != 0.0,
            Self::Str(s) => s.eq_ignore_ascii_case("true") || s == "-1" || s == "1",
            Self::Empty | Self::Object(_) => false,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(n) => Some(*n),
            Self::Float(n) if n.is_finite() => Some(*n as i64),
            Self::Bool(b) => Some(if *b { -1 } else { 0 }),
            Self::Str(s) => s.trim().parse::<i64>().ok(),
            Self::Empty | Self::Float(_) | Self::Object(_) => None,
        }
    }
}

/// Dispatch invocation kind (mirrors Win32 `DISPATCH_PROPERTYGET`/`PUT`/`METHOD`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvokeKind {
    Get,
    Put,
    Method,
}

/// Stable DISPID constants shared across `GetIDsOfNames` and `Invoke`.
pub mod dispid {
    // Application (100..)
    pub const NAME: i32 = 100;
    pub const VERSION: i32 = 101;
    pub const VISIBLE: i32 = 102;
    pub const DISPLAY_ALERTS: i32 = 103;
    pub const WORKBOOKS: i32 = 104;
    pub const ACTIVE_WORKBOOK: i32 = 105;
    pub const ACTIVE_SHEET: i32 = 106;
    pub const QUIT: i32 = 107;
    pub const CALCULATE: i32 = 108;

    // Collection / Workbook / Worksheet (200..)
    pub const COUNT: i32 = 200;
    pub const ITEM: i32 = 0; // DISPID_VALUE
    pub const ADD: i32 = 201;
    pub const OPEN: i32 = 202;
    pub const FULL_NAME: i32 = 203;
    pub const READ_ONLY: i32 = 204;
    pub const SAVED: i32 = 205;
    pub const HAS_MACROS: i32 = 206;
    pub const WORKSHEETS: i32 = 207;
    pub const SAVE: i32 = 208;
    pub const SAVE_AS: i32 = 209;
    pub const CLOSE: i32 = 210;
    pub const INDEX: i32 = 211;
    pub const RANGE: i32 = 212;
    pub const CELLS: i32 = 213;

    // Range (300..)
    pub const VALUE: i32 = 300;
    pub const VALUE2: i32 = 301;
    pub const FORMULA: i32 = 302;
    pub const TEXT: i32 = 303;
    pub const ADDRESS: i32 = 304;
    pub const ROW: i32 = 305;
    pub const COLUMN: i32 = 306;
    pub const CLEAR_CONTENTS: i32 = 307;
}

struct OpenWorkbook {
    name: String,
    path: Option<PathBuf>,
    read_only: bool,
    saved: bool,
    doc: Document,
    source: Source,
    active_sheet: usize,
}

/// Stateful COM Automation server engine holding open workbooks and application flags.
pub struct AutomationState {
    visible: bool,
    display_alerts: bool,
    quit_requested: bool,
    next_wb_id: usize,
    active_wb_id: Option<usize>,
    workbooks: BTreeMap<usize, OpenWorkbook>,
}

impl Default for AutomationState {
    fn default() -> Self {
        Self::new()
    }
}

impl AutomationState {
    pub fn new() -> Self {
        Self {
            visible: false,
            display_alerts: true,
            quit_requested: false,
            next_wb_id: 1,
            active_wb_id: None,
            workbooks: BTreeMap::new(),
        }
    }

    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    pub fn open_workbook_count(&self) -> usize {
        self.workbooks.len()
    }

    /// Resolve a member name on `target` to a DISPID (case-insensitive per COM Automation).
    pub fn resolve_dispid(&self, target: &ComTarget, name: &str) -> Option<i32> {
        let lower = name.trim().to_ascii_lowercase();
        match target {
            ComTarget::Application => match lower.as_str() {
                "name" => Some(dispid::NAME),
                "version" => Some(dispid::VERSION),
                "visible" => Some(dispid::VISIBLE),
                "displayalerts" => Some(dispid::DISPLAY_ALERTS),
                "workbooks" => Some(dispid::WORKBOOKS),
                "activeworkbook" => Some(dispid::ACTIVE_WORKBOOK),
                "activesheet" => Some(dispid::ACTIVE_SHEET),
                "quit" => Some(dispid::QUIT),
                "calculate" => Some(dispid::CALCULATE),
                _ => None,
            },
            ComTarget::Workbooks => match lower.as_str() {
                "count" => Some(dispid::COUNT),
                "item" => Some(dispid::ITEM),
                "add" => Some(dispid::ADD),
                "open" => Some(dispid::OPEN),
                _ => None,
            },
            ComTarget::Workbook(_) => match lower.as_str() {
                "name" => Some(dispid::NAME),
                "fullname" => Some(dispid::FULL_NAME),
                "readonly" => Some(dispid::READ_ONLY),
                "saved" => Some(dispid::SAVED),
                "hasmacros" => Some(dispid::HAS_MACROS),
                "worksheets" | "sheets" => Some(dispid::WORKSHEETS),
                "activesheet" => Some(dispid::ACTIVE_SHEET),
                "save" => Some(dispid::SAVE),
                "saveas" => Some(dispid::SAVE_AS),
                "close" => Some(dispid::CLOSE),
                _ => None,
            },
            ComTarget::Worksheets(_) => match lower.as_str() {
                "count" => Some(dispid::COUNT),
                "item" => Some(dispid::ITEM),
                "add" => Some(dispid::ADD),
                _ => None,
            },
            ComTarget::Worksheet(_, _) => match lower.as_str() {
                "name" => Some(dispid::NAME),
                "index" => Some(dispid::INDEX),
                "range" => Some(dispid::RANGE),
                "cells" => Some(dispid::CELLS),
                "calculate" => Some(dispid::CALCULATE),
                _ => None,
            },
            ComTarget::Range { .. } => match lower.as_str() {
                "value" => Some(dispid::VALUE),
                "value2" => Some(dispid::VALUE2),
                "formula" => Some(dispid::FORMULA),
                "text" => Some(dispid::TEXT),
                "address" => Some(dispid::ADDRESS),
                "row" => Some(dispid::ROW),
                "column" => Some(dispid::COLUMN),
                "count" => Some(dispid::COUNT),
                "clearcontents" => Some(dispid::CLEAR_CONTENTS),
                _ => None,
            },
        }
    }

    /// Invoke a resolved `dispid` on `target` with `kind` and positional `args`.
    pub fn invoke(
        &mut self,
        target: &ComTarget,
        id: i32,
        kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match target {
            ComTarget::Application => self.invoke_application(id, kind, args),
            ComTarget::Workbooks => self.invoke_workbooks(id, kind, args),
            ComTarget::Workbook(wb_id) => self.invoke_workbook(*wb_id, id, kind, args),
            ComTarget::Worksheets(wb_id) => self.invoke_worksheets(*wb_id, id, kind, args),
            ComTarget::Worksheet(wb_id, sheet_idx) => {
                self.invoke_worksheet(*wb_id, *sheet_idx, id, kind, args)
            }
            ComTarget::Range {
                wb_id,
                sheet_idx,
                r1,
                c1,
                r2,
                c2,
            } => self.invoke_range(*wb_id, *sheet_idx, *r1, *c1, *r2, *c2, id, kind, args),
        }
    }

    fn invoke_application(
        &mut self,
        id: i32,
        kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::NAME => Ok(ComValue::Str("ibisOffice".to_owned())),
            dispid::VERSION => Ok(ComValue::Str(APP_VERSION.to_owned())),
            dispid::VISIBLE => {
                if kind == InvokeKind::Put {
                    if let Some(v) = args.first() {
                        self.visible = v.as_bool();
                    }
                    Ok(ComValue::Empty)
                } else {
                    Ok(ComValue::Bool(self.visible))
                }
            }
            dispid::DISPLAY_ALERTS => {
                if kind == InvokeKind::Put {
                    if let Some(v) = args.first() {
                        self.display_alerts = v.as_bool();
                    }
                    Ok(ComValue::Empty)
                } else {
                    Ok(ComValue::Bool(self.display_alerts))
                }
            }
            dispid::WORKBOOKS => Ok(ComValue::Object(ComTarget::Workbooks)),
            dispid::ACTIVE_WORKBOOK => match self.active_wb_id {
                Some(wb_id) if self.workbooks.contains_key(&wb_id) => {
                    Ok(ComValue::Object(ComTarget::Workbook(wb_id)))
                }
                _ => Ok(ComValue::Empty),
            },
            dispid::ACTIVE_SHEET => match self.active_wb_id {
                Some(wb_id) => {
                    let Some(wb) = self.workbooks.get(&wb_id) else {
                        return Ok(ComValue::Empty);
                    };
                    if wb.doc.presentation().slides.is_empty() {
                        Ok(ComValue::Empty)
                    } else {
                        let idx = wb.active_sheet.min(wb.doc.presentation().slides.len() - 1);
                        Ok(ComValue::Object(ComTarget::Worksheet(wb_id, idx)))
                    }
                }
                None => Ok(ComValue::Empty),
            },
            dispid::QUIT => {
                self.quit_requested = true;
                Ok(ComValue::Empty)
            }
            dispid::CALCULATE => Ok(ComValue::Empty),
            _ => Err(format!("Application: unsupported DISPID {id}")),
        }
    }

    fn invoke_workbooks(
        &mut self,
        id: i32,
        _kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::COUNT => Ok(ComValue::Int(self.workbooks.len() as i64)),
            dispid::ADD => {
                if self.workbooks.len() >= MAX_OPEN_WORKBOOKS {
                    return Err("Workbooks.Add: open workbook limit exceeded".to_owned());
                }
                let bytes = ibis_formats::blank_file(Kind::Workbook)
                    .map_err(|e| format!("Workbooks.Add failed: {e}"))?;
                let opened = ibis_formats::open(bytes)
                    .map_err(|e| format!("Workbooks.Add open failed: {e}"))?;
                let wb_id = self.next_wb_id;
                self.next_wb_id += 1;
                let wb = OpenWorkbook {
                    name: format!("Book{wb_id}.xlsx"),
                    path: None,
                    read_only: false,
                    saved: true,
                    doc: Document::new(opened.presentation),
                    source: opened.source,
                    active_sheet: 0,
                };
                self.workbooks.insert(wb_id, wb);
                self.active_wb_id = Some(wb_id);
                Ok(ComValue::Object(ComTarget::Workbook(wb_id)))
            }
            dispid::OPEN => {
                if self.workbooks.len() >= MAX_OPEN_WORKBOOKS {
                    return Err("Workbooks.Open: open workbook limit exceeded".to_owned());
                }
                let raw_path = args
                    .first()
                    .map(ComValue::as_text)
                    .unwrap_or_default();
                let path = PathBuf::from(raw_path.trim());
                if raw_path.trim().is_empty() {
                    return Err("Workbooks.Open requires a file path".to_owned());
                }
                let read_only = args.get(1).is_some_and(ComValue::as_bool);
                let data = std::fs::read(&path)
                    .map_err(|e| format!("Workbooks.Open failed to read {}: {e}", path.display()))?;
                let opened = ibis_formats::open(data)
                    .map_err(|e| format!("Workbooks.Open failed to parse {}: {e}", path.display()))?;
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Workbook.xlsx")
                    .to_owned();
                let wb_id = self.next_wb_id;
                self.next_wb_id += 1;
                // R10: `.xlsm` opens with macros disabled by default; auto-macros never run automatically.
                let wb = OpenWorkbook {
                    name,
                    path: Some(path),
                    read_only,
                    saved: true,
                    doc: Document::new(opened.presentation),
                    source: opened.source,
                    active_sheet: 0,
                };
                self.workbooks.insert(wb_id, wb);
                self.active_wb_id = Some(wb_id);
                Ok(ComValue::Object(ComTarget::Workbook(wb_id)))
            }
            dispid::ITEM => {
                let key = args
                    .first()
                    .ok_or_else(|| "Workbooks.Item requires index or name".to_owned())?;
                if let Some(one_based) = key.as_i64() {
                    if one_based < 1 {
                        return Err("Workbooks.Item index out of range".to_owned());
                    }
                    let wb_id = self
                        .workbooks
                        .keys()
                        .nth((one_based - 1) as usize)
                        .copied()
                        .ok_or_else(|| "Workbooks.Item index out of range".to_owned())?;
                    Ok(ComValue::Object(ComTarget::Workbook(wb_id)))
                } else {
                    let needle = key.as_text();
                    let wb_id = self
                        .workbooks
                        .iter()
                        .find(|(_, wb)| wb.name.eq_ignore_ascii_case(&needle))
                        .map(|(&id, _)| id)
                        .ok_or_else(|| format!("Workbooks.Item: workbook `{needle}` not found"))?;
                    Ok(ComValue::Object(ComTarget::Workbook(wb_id)))
                }
            }
            _ => Err(format!("Workbooks: unsupported DISPID {id}")),
        }
    }

    fn invoke_workbook(
        &mut self,
        wb_id: usize,
        id: i32,
        _kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::NAME => {
                let wb = self.wb(wb_id)?;
                Ok(ComValue::Str(wb.name.clone()))
            }
            dispid::FULL_NAME => {
                let wb = self.wb(wb_id)?;
                Ok(ComValue::Str(
                    wb.path
                        .as_ref()
                        .map(|p| p.to_string_lossy().into_owned())
                        .unwrap_or_else(|| wb.name.clone()),
                ))
            }
            dispid::READ_ONLY => Ok(ComValue::Bool(self.wb(wb_id)?.read_only)),
            dispid::SAVED => Ok(ComValue::Bool(self.wb(wb_id)?.saved)),
            dispid::HAS_MACROS => Ok(ComValue::Bool(self.wb(wb_id)?.source.has_vba_project())),
            dispid::WORKSHEETS => {
                let _ = self.wb(wb_id)?;
                Ok(ComValue::Object(ComTarget::Worksheets(wb_id)))
            }
            dispid::ACTIVE_SHEET => {
                let wb = self.wb(wb_id)?;
                let len = wb.doc.presentation().slides.len();
                if len == 0 {
                    Ok(ComValue::Empty)
                } else {
                    Ok(ComValue::Object(ComTarget::Worksheet(
                        wb_id,
                        wb.active_sheet.min(len - 1),
                    )))
                }
            }
            dispid::SAVE => {
                self.save_workbook(wb_id)?;
                Ok(ComValue::Empty)
            }
            dispid::SAVE_AS => {
                let raw = args
                    .first()
                    .map(ComValue::as_text)
                    .unwrap_or_default();
                if raw.trim().is_empty() {
                    return Err("Workbook.SaveAs requires a target path".to_owned());
                }
                let dest = PathBuf::from(raw.trim());
                let wb = self.wb_mut(wb_id)?;
                let bytes = wb
                    .source
                    .save(wb.doc.presentation(), SaveOptions::default())
                    .map_err(|e| format!("Workbook.SaveAs serialize failed: {e}"))?;
                std::fs::write(&dest, bytes)
                    .map_err(|e| format!("Workbook.SaveAs write failed for {}: {e}", dest.display()))?;
                wb.name = dest
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&wb.name)
                    .to_owned();
                wb.path = Some(dest);
                wb.read_only = false;
                wb.saved = true;
                Ok(ComValue::Empty)
            }
            dispid::CLOSE => {
                let save_changes = args.first().is_some_and(ComValue::as_bool);
                if save_changes {
                    self.save_workbook(wb_id)?;
                }
                self.workbooks.remove(&wb_id);
                if self.active_wb_id == Some(wb_id) {
                    self.active_wb_id = self.workbooks.keys().next_back().copied();
                }
                Ok(ComValue::Empty)
            }
            _ => Err(format!("Workbook: unsupported DISPID {id}")),
        }
    }

    fn save_workbook(&mut self, wb_id: usize) -> Result<(), String> {
        let wb = self.wb_mut(wb_id)?;
        if wb.read_only {
            return Err("Workbook.Save denied: workbook is read-only".to_owned());
        }
        let path = wb
            .path
            .clone()
            .ok_or_else(|| "Workbook.Save requires an existing file path (use SaveAs)".to_owned())?;
        let bytes = wb
            .source
            .save(wb.doc.presentation(), SaveOptions::default())
            .map_err(|e| format!("Workbook.Save serialize failed: {e}"))?;
        std::fs::write(&path, bytes)
            .map_err(|e| format!("Workbook.Save write failed for {}: {e}", path.display()))?;
        wb.saved = true;
        Ok(())
    }

    fn invoke_worksheets(
        &mut self,
        wb_id: usize,
        id: i32,
        _kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::COUNT => {
                let wb = self.wb(wb_id)?;
                Ok(ComValue::Int(wb.doc.presentation().slides.len() as i64))
            }
            dispid::ITEM => {
                let key = args
                    .first()
                    .ok_or_else(|| "Worksheets.Item requires index or name".to_owned())?;
                let wb = self.wb(wb_id)?;
                let slides = &wb.doc.presentation().slides;
                if let Some(one_based) = key.as_i64() {
                    if one_based < 1 || (one_based as usize) > slides.len() {
                        return Err("Worksheets.Item index out of range".to_owned());
                    }
                    Ok(ComValue::Object(ComTarget::Worksheet(
                        wb_id,
                        (one_based - 1) as usize,
                    )))
                } else {
                    let needle = key.as_text();
                    let idx = sheet_names(wb)
                        .iter()
                        .position(|n| n.eq_ignore_ascii_case(&needle))
                        .ok_or_else(|| format!("Worksheets.Item: sheet `{needle}` not found"))?;
                    Ok(ComValue::Object(ComTarget::Worksheet(wb_id, idx)))
                }
            }
            dispid::ADD => {
                let wb = self.wb_mut(wb_id)?;
                if wb.read_only {
                    return Err("Worksheets.Add denied: workbook is read-only".to_owned());
                }
                let index = wb.doc.presentation().slides.len();
                let requested = args
                    .first()
                    .map(ComValue::as_text)
                    .filter(|s| !s.trim().is_empty());
                let name = requested.unwrap_or_else(|| format!("Sheet{}", index + 1));
                let next_slide_id = wb
                    .doc
                    .presentation()
                    .slides
                    .iter()
                    .map(|s| s.id.0)
                    .max()
                    .unwrap_or(0)
                    + 1;
                let next_shape_id = wb
                    .doc
                    .presentation()
                    .slides
                    .iter()
                    .flat_map(|s| s.shapes.iter().map(|sh| sh.id.0))
                    .max()
                    .unwrap_or(0)
                    + 1;
                wb.doc
                    .execute(vec![Command::Sheet(SheetCommand::AddSheet {
                        index,
                        name,
                        sheet: SlideId(next_slide_id),
                        shape: ShapeId(next_shape_id),
                    })])
                    .map_err(|e| format!("Worksheets.Add failed: {e:?}"))?;
                wb.saved = false;
                wb.active_sheet = index;
                Ok(ComValue::Object(ComTarget::Worksheet(wb_id, index)))
            }
            _ => Err(format!("Worksheets: unsupported DISPID {id}")),
        }
    }

    fn invoke_worksheet(
        &mut self,
        wb_id: usize,
        sheet_idx: usize,
        id: i32,
        kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::NAME => {
                if kind == InvokeKind::Put {
                    let new_name = args
                        .first()
                        .map(ComValue::as_text)
                        .unwrap_or_default();
                    let wb = self.wb_mut(wb_id)?;
                    if wb.read_only {
                        return Err("Worksheet.Name denied: workbook is read-only".to_owned());
                    }
                    let sid = wb
                        .doc
                        .presentation()
                        .slides
                        .get(sheet_idx)
                        .map(|s| s.id)
                        .ok_or_else(|| "Worksheet index out of range".to_owned())?;
                    wb.doc
                        .execute(vec![Command::Sheet(SheetCommand::RenameSheet {
                            sheet: sid,
                            name: new_name,
                        })])
                        .map_err(|e| format!("Worksheet.Name rename failed: {e:?}"))?;
                    wb.saved = false;
                    Ok(ComValue::Empty)
                } else {
                    let wb = self.wb(wb_id)?;
                    let names = sheet_names(wb);
                    let name = names
                        .get(sheet_idx)
                        .cloned()
                        .ok_or_else(|| "Worksheet index out of range".to_owned())?;
                    Ok(ComValue::Str(name))
                }
            }
            dispid::INDEX => Ok(ComValue::Int((sheet_idx + 1) as i64)),
            dispid::RANGE => {
                let a1 = args
                    .first()
                    .map(ComValue::as_text)
                    .unwrap_or_default();
                let (r1, c1, r2, c2) = parse_a1_range(&a1)
                    .ok_or_else(|| format!("Worksheet.Range: invalid A1 address `{a1}`"))?;
                Ok(ComValue::Object(ComTarget::Range {
                    wb_id,
                    sheet_idx,
                    r1,
                    c1,
                    r2,
                    c2,
                }))
            }
            dispid::CELLS => {
                let r = args
                    .first()
                    .and_then(ComValue::as_i64)
                    .ok_or_else(|| "Worksheet.Cells requires 1-based row".to_owned())?;
                let c = args
                    .get(1)
                    .and_then(ComValue::as_i64)
                    .ok_or_else(|| "Worksheet.Cells requires 1-based column".to_owned())?;
                if !(1..=1_048_576).contains(&r) || !(1..=16_384).contains(&c) {
                    return Err("Worksheet.Cells coordinates out of range".to_owned());
                }
                let (row, col) = ((r - 1) as u32, (c - 1) as u32);
                Ok(ComValue::Object(ComTarget::Range {
                    wb_id,
                    sheet_idx,
                    r1: row,
                    c1: col,
                    r2: row,
                    c2: col,
                }))
            }
            dispid::CALCULATE => Ok(ComValue::Empty),
            _ => Err(format!("Worksheet: unsupported DISPID {id}")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn invoke_range(
        &mut self,
        wb_id: usize,
        sheet_idx: usize,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
        id: i32,
        kind: InvokeKind,
        args: &[ComValue],
    ) -> Result<ComValue, String> {
        match id {
            dispid::VALUE | dispid::VALUE2 => {
                if kind == InvokeKind::Put {
                    let val = args.first().cloned().unwrap_or(ComValue::Empty);
                    let input = com_value_to_cell_input(&val);
                    self.write_range_input(wb_id, sheet_idx, r1, c1, r2, c2, input)?;
                    Ok(ComValue::Empty)
                } else {
                    let wb = self.wb(wb_id)?;
                    Ok(read_cell_com_value(wb, sheet_idx, r1, c1)?)
                }
            }
            dispid::FORMULA => {
                if kind == InvokeKind::Put {
                    let raw = args
                        .first()
                        .map(ComValue::as_text)
                        .unwrap_or_default();
                    let input = if let Some(stripped) = raw.strip_prefix('=') {
                        CellInput::Formula(stripped.to_owned())
                    } else if raw.is_empty() {
                        CellInput::Clear
                    } else {
                        CellInput::Value(CellValue::Text(raw))
                    };
                    self.write_range_input(wb_id, sheet_idx, r1, c1, r2, c2, input)?;
                    Ok(ComValue::Empty)
                } else {
                    let wb = self.wb(wb_id)?;
                    let sheet = workbook_sheet(wb, sheet_idx)?;
                    if let Some(cell) = sheet.cell(r1, c1)
                        && let Some(ref f) = cell.formula
                    {
                        return Ok(ComValue::Str(format!("={f}")));
                    }
                    Ok(read_cell_com_value(wb, sheet_idx, r1, c1)?)
                }
            }
            dispid::TEXT => {
                let wb = self.wb(wb_id)?;
                Ok(ComValue::Str(read_cell_com_value(wb, sheet_idx, r1, c1)?.as_text()))
            }
            dispid::ADDRESS => {
                let addr = if r1 == r2 && c1 == c2 {
                    format_abs_a1(r1, c1)
                } else {
                    format!("{}:{}", format_abs_a1(r1, c1), format_abs_a1(r2, c2))
                };
                Ok(ComValue::Str(addr))
            }
            dispid::ROW => Ok(ComValue::Int((r1 + 1) as i64)),
            dispid::COLUMN => Ok(ComValue::Int((c1 + 1) as i64)),
            dispid::COUNT => {
                let rows = (r2.saturating_sub(r1) + 1) as i64;
                let cols = (c2.saturating_sub(c1) + 1) as i64;
                Ok(ComValue::Int(rows.saturating_mul(cols)))
            }
            dispid::CLEAR_CONTENTS => {
                self.write_range_input(wb_id, sheet_idx, r1, c1, r2, c2, CellInput::Clear)?;
                Ok(ComValue::Empty)
            }
            _ => Err(format!("Range: unsupported DISPID {id}")),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn write_range_input(
        &mut self,
        wb_id: usize,
        sheet_idx: usize,
        r1: u32,
        c1: u32,
        r2: u32,
        c2: u32,
        input: CellInput,
    ) -> Result<(), String> {
        let wb = self.wb_mut(wb_id)?;
        if wb.read_only {
            return Err("Range write denied: workbook is read-only".to_owned());
        }
        let sid = wb
            .doc
            .presentation()
            .slides
            .get(sheet_idx)
            .map(|s| s.id)
            .ok_or_else(|| "Worksheet index out of range".to_owned())?;
        let rows = (r2.saturating_sub(r1) as usize) + 1;
        let cols = (c2.saturating_sub(c1) as usize) + 1;
        let total = rows.saturating_mul(cols);
        if total > MAX_RANGE_CELLS {
            return Err("Range write exceeds safety limit (65536 cells)".to_owned());
        }
        // limit-ok: bounded by MAX_RANGE_CELLS (65,536 cells)
        let mut edits = Vec::with_capacity(total);
        for r in r1..=r2 {
            for c in c1..=c2 {
                edits.push(CellEdit {
                    row: r,
                    column: c,
                    input: input.clone(),
                });
            }
        }
        wb.doc
            .execute(vec![Command::Sheet(SheetCommand::SetCells {
                sheet: sid,
                edits,
            })])
            .map_err(|e| format!("Range write failed: {e:?}"))?;
        wb.saved = false;
        Ok(())
    }

    fn wb(&self, wb_id: usize) -> Result<&OpenWorkbook, String> {
        self.workbooks
            .get(&wb_id)
            .ok_or_else(|| format!("Workbook {wb_id} is closed"))
    }

    fn wb_mut(&mut self, wb_id: usize) -> Result<&mut OpenWorkbook, String> {
        self.workbooks
            .get_mut(&wb_id)
            .ok_or_else(|| format!("Workbook {wb_id} is closed"))
    }
}

fn sheet_names(wb: &OpenWorkbook) -> Vec<String> {
    if let Some(meta) = wb.doc.presentation().workbook.as_deref()
        && !meta.sheets.is_empty()
    {
        return meta.sheets.iter().map(|s| s.name.clone()).collect();
    }
    (0..wb.doc.presentation().slides.len())
        .map(|i| format!("Sheet{}", i + 1))
        .collect()
}

fn workbook_sheet(wb: &OpenWorkbook, sheet_idx: usize) -> Result<&ibis_doc_model::Sheet, String> {
    let slide = wb
        .doc
        .presentation()
        .slides
        .get(sheet_idx)
        .ok_or_else(|| "Worksheet index out of range".to_owned())?;
    slide
        .shapes
        .iter()
        .find_map(|sh| match &sh.kind {
            ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet.as_ref()),
            _ => None,
        })
        .ok_or_else(|| "Slide has no Sheet content".to_owned())
}

fn read_cell_com_value(wb: &OpenWorkbook, sheet_idx: usize, row: u32, col: u32) -> Result<ComValue, String> {
    let sheet = workbook_sheet(wb, sheet_idx)?;
    let Some(cell) = sheet.cell(row, col) else {
        return Ok(ComValue::Empty);
    };
    Ok(match &cell.value {
        CellValue::Empty => ComValue::Empty,
        CellValue::Number(n) => ComValue::Float(*n),
        CellValue::Text(s) => ComValue::Str(s.clone()),
        CellValue::Bool(b) => ComValue::Bool(*b),
        CellValue::Error(e) => ComValue::Str(e.as_str().to_owned()),
    })
}

fn com_value_to_cell_input(v: &ComValue) -> CellInput {
    match v {
        ComValue::Empty => CellInput::Clear,
        ComValue::Bool(b) => CellInput::Value(CellValue::Bool(*b)),
        ComValue::Int(n) => CellInput::Value(CellValue::Number(*n as f64)),
        ComValue::Float(n) => CellInput::Value(CellValue::Number(*n)),
        ComValue::Str(s) => {
            if let Some(formula) = s.strip_prefix('=') {
                CellInput::Formula(formula.to_owned())
            } else {
                CellInput::Value(CellValue::Text(s.clone()))
            }
        }
        ComValue::Object(_) => CellInput::Clear,
    }
}

fn parse_col(s: &str) -> Option<u32> {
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
    let zero = col.checked_sub(1)?;
    (zero < 16_384).then_some(zero)
}

fn parse_a1_cell(s: &str) -> Option<(u32, u32)> {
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
    let col = parse_col(&s[col_start..i])?;
    if bytes.get(i) == Some(&b'$') {
        i += 1;
    }
    let row_str = &s[i..];
    if row_str.is_empty() || !row_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let row = row_str.parse::<u32>().ok()?.checked_sub(1)?;
    (row < 1_048_576).then_some((row, col))
}

/// Parse `"A1"` or `"A1:C5"` into 0-based `(r1, c1, r2, c2)`.
pub fn parse_a1_range(s: &str) -> Option<(u32, u32, u32, u32)> {
    let trimmed = s.trim();
    if let Some((a, b)) = trimmed.split_once(':') {
        let (r1, c1) = parse_a1_cell(a)?;
        let (r2, c2) = parse_a1_cell(b)?;
        Some((r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)))
    } else {
        let (r, c) = parse_a1_cell(trimmed)?;
        Some((r, c, r, c))
    }
}

fn format_col(col: u32) -> String {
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

fn format_abs_a1(row: u32, col: u32) -> String {
    format!("${}${}", format_col(col), row + 1)
}

/// Confirm the ABI constant from `ibis-vba-abi` is linked cleanly without static VBA engine coupling.
pub fn vba_abi_version() -> u32 {
    ibis_vba_abi::IBIS_VBA_ABI_VERSION
}

/// Check whether the sibling `ibis_vba.dll` exists beside `exe_path` (`bin\ibis_vba.dll`).
pub fn sibling_vba_dll_path(exe_path: &Path) -> Option<PathBuf> {
    let dir = exe_path.parent()?;
    let candidate = dir.join("ibis_vba.dll");
    if candidate.is_file() {
        return Some(candidate);
    }
    let bin_candidate = dir.join("bin").join("ibis_vba.dll");
    if bin_candidate.is_file() {
        return Some(bin_candidate);
    }
    None
}
