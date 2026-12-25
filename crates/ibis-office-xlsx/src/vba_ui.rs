// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Thin GPUI shell for Excel VBA / VBE (GitHub issue #252 Phase 3):
//! - VBE Panel (`vba_editor_panel`): module selector, code editor, diagnostics, code completion
//!   (including D4 SQLite schema), Immediate output, live debugger (breakpoints, step-in/step-over,
//!   continue, stop, read-only watch eval), and `.xlsm` save/reload round-trip (`T27`, `T28`, `T30`).
//! - Macros Runner Dialog (`vba_macros_panel`): list workbook procedures, Run / Edit / Close (`T26`, `T32`, `T33`).
//! - Macro Recorder (`toggle_vba_macro_recording`, `record_vba_sheet_commands`): captures real
//!   spreadsheet edits and delegates VBA codegen to `ibis_vba.dll` (`T29`).
//! - Live UserForm Dialog (`vba_userform_panel`): modal/modeless controls via `*_row` + `ActionBar`
//!   with 2-way `ControlSource` sync (`T16`).
//!
//! Architecture & UI rules strictly enforced (`RT1`, `RT3`, `uiDesignRule.md`):
//! - Never imports `ibis-vba` or `ibis-vba-runtime`; all execution goes through `vba_loader` / `vba_bridge`.
//! - All inputs use `*_row` (`text_field_row`, `dropdown_row`, `control_row`, `checkbox_row`).
//! - All dialog footers use `action_bar()`.
//! - All menus/dropdowns/context menus use shared `PopupMenu` (`Dropdown::with_button` / `open_popup_entries`).
//! - Zero `deferred(`, `anchored(`, `POPUP_PRIORITY`, `Instant::now`, `SystemTime::now`, `thread_local!`.

use std::path::PathBuf;

use gpui_kit::component::input::{InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, v_flex};
use gpui_kit::*;
use ibis_doc_model::{CellInput, Command, SheetCommand, SlideId, StyleChange};
use serde_json::{Value as Json, json};

use crate::ext::*;
use crate::shell::chrome::{ShownNumber, ShownText, SpinnerSpec, Typed};
use crate::shell::chrome::{
    ActionButtonKind, ActionDefinition, Dropdown, MenuEntry, MenuItem, SidebarPanel, action_bar,
    action_button, checkbox_button, checkbox_row, control_row, dropdown_button, dropdown_row,
    panel_note, section_heading, text_area_field, text_field, text_field_row,
};
use crate::shell::editor::BaseEditor;
use crate::shell::i18n::text;
use crate::vba_bridge;
use crate::vba_loader::{self, OwnedVbaSession, VbaRuntime};

const MAX_RECORDED_ACTIONS: usize = 4096;

/// One VBA module held in the VBE UI buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VbaModuleDraft {
    pub name: String,
    pub kind: String,
    pub source: String,
}

/// One syntax diagnostic returned by `ibis_vba.dll`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VbaDiagnostic {
    pub module: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// One completion candidate returned by `ibis_vba.dll` (VBA / Excel OM / D4 SQLite schema).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VbaCompletion {
    pub label: String,
    pub kind: String,
    pub detail: String,
}

/// Paused debugger frame state mirrored from `ibis_vba.dll`.
#[derive(Clone, Debug, Default)]
pub struct VbaDebugView {
    pub active: bool,
    pub status: String,
    pub module: Option<String>,
    pub procedure: Option<String>,
    pub line: Option<usize>,
    pub locals: Vec<(String, String)>,
    pub call_stack: Vec<String>,
    pub last_eval: Option<String>,
    pub error: Option<String>,
}

/// The line of the breakpoint field: the second line (the first statement of a macro) until another is typed.
fn breakpoint_shown() -> ShownNumber {
    ShownNumber::one(2, 1.0, SpinnerSpec::new(1.0, 5).integer_only())
}

/// Active VBE Panel state (`Panels::vba_editor`).
pub struct VbaEditorPanel {
    pub modules: Vec<VbaModuleDraft>,
    pub active_module: usize,
    pub code_field: Entity<TextareaState>,
    pub proc_field: Entity<InputState>,
    pub breakpoint_field: Entity<InputState>,
    pub watch_field: Entity<InputState>,
    pub sqlite_field: Entity<InputState>,
    pub diagnostics: Vec<VbaDiagnostic>,
    pub completions: Vec<VbaCompletion>,
    pub immediate_output: Vec<String>,
    pub status_message: String,
    pub debug: VbaDebugView,
    pub breakpoints: Vec<(String, usize)>,
    pub dll_override: Option<PathBuf>,
    debug_session: Option<OwnedVbaSession>,
    pub dirty: bool,
}

/// Macro Runner Dialog state (`Panels::vba_macros`).
pub struct VbaMacrosPanel {
    pub procedures: Vec<String>,
    pub selected: usize,
    pub status_message: String,
    pub dll_override: Option<PathBuf>,
}

/// Active macro recording session (`State::vba_recording`).
#[derive(Clone, Debug, Default)]
pub struct VbaRecordingState {
    pub macro_name: String,
    pub actions: Vec<Json>,
    pub dll_override: Option<PathBuf>,
}

/// Live UserForm control state rendered via `*_row` (`T16`).
#[derive(Clone, Debug)]
pub struct VbaUserFormControl {
    pub name: String,
    pub kind: String,
    pub caption: String,
    pub value: String,
    pub checked: bool,
    pub numeric_value: i64,
    pub min: i64,
    pub max: i64,
    pub items: Vec<String>,
    pub selected_index: i32,
    pub control_source: Option<String>,
    pub group_name: Option<String>,
    pub text_input: Option<Entity<InputState>>,
}

/// Active Live UserForm dialog state (`Panels::vba_userform`, `T16`).
pub struct VbaUserFormPanel {
    pub form_name: String,
    pub modal: bool,
    pub cancel_query_close: bool,
    pub visible: bool,
    pub unloaded: bool,
    pub controls: Vec<VbaUserFormControl>,
    pub events: Vec<String>,
    pub dll_override: Option<PathBuf>,
}

fn col_to_letters(mut col: u32) -> String {
    let mut out = Vec::new();
    loop {
        out.push((b'A' + (col % 26) as u8) as char);
        if col < 26 {
            break;
        }
        col = col / 26 - 1;
    }
    out.into_iter().rev().collect()
}

fn a1_addr(row: u32, col: u32) -> String {
    format!("{}{}", col_to_letters(col), row + 1)
}

fn extract_runnable_procs(modules: &[VbaModuleDraft]) -> Vec<String> {
    let mut out = Vec::new();
    for m in modules {
        if m.kind.eq_ignore_ascii_case("class") {
            continue;
        }
        for line in m.source.lines() {
            let trimmed = line.trim();
            let lower = trimmed.to_ascii_lowercase();
            for prefix in ["public sub ", "sub "] {
                if let Some(rest) = lower.strip_prefix(prefix) {
                    let raw = &trimmed[prefix.len()..];
                    let end = raw
                        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .unwrap_or(raw.len());
                    let name = &raw[..end];
                    // Parameterless Sub only
                    let after = rest[end..].trim_start();
                    if !name.is_empty() && (after.is_empty() || after.starts_with("()")) {
                        out.push(format!("{}.{}", m.name, name));
                    }
                    break;
                }
            }
        }
    }
    out
}

fn modules_to_json(modules: &[VbaModuleDraft]) -> Json {
    let arr: Vec<Json> = modules
        .iter()
        .map(|m| {
            json!({
                "name": m.name,
                "kind": m.kind,
                "source": m.source,
            })
        })
        .collect();
    json!({ "modules": arr })
}

fn default_module_draft() -> VbaModuleDraft {
    VbaModuleDraft {
        name: "Module1".to_owned(),
        kind: "standard".to_owned(),
        source: "Public Sub Macro1()\n    Worksheets(1).Range(\"A1\").Value = \"Hello VBA\"\nEnd Sub\n".to_owned(),
    }
}

fn with_vba_runtime<T>(
    editor: &mut BaseEditor,
    dll_override: Option<&PathBuf>,
    cx: &mut Context<BaseEditor>,
    f: impl FnOnce(&mut BaseEditor, &VbaRuntime, &mut Context<BaseEditor>) -> Result<T, String>,
) -> Result<T, String> {
    match dll_override {
        Some(path) => match vba_loader::load_for_editor_or_alert(editor, Some(path.as_path()), cx) {
            Ok(Some(rt)) => f(editor, &rt, cx),
            Ok(None) => Err("VBA runtime unavailable".to_owned()),
            Err(e) => Err(e.to_string()),
        },
        None => match vba_loader::load_default() {
            Ok(rt) => f(editor, rt, cx),
            Err(e) => {
                let (title, body) = vba_loader::alert_for_load_error(&e);
                editor.show_alert(title.into(), body.into(), cx);
                Err(e.to_string())
            }
        },
    }
}

fn load_workbook_modules_via_rt(editor: &BaseEditor, rt: &VbaRuntime) -> Vec<VbaModuleDraft> {
    if let Some(st) = editor.sheet_state()
        && !st.vba_project_modules.is_empty()
    {
        return st.vba_project_modules.clone();
    }
    if let Some(bin) = editor
        .source
        .as_deref()
        .and_then(|src| src.vba_project_bytes().ok().flatten())
        && let Ok(mut sess) = rt.new_session()
        && sess.load_vba_project(&bin).is_ok()
        && let Ok(val) = sess.vbe_list_modules_json()
        && let Some(arr) = val.get("modules").and_then(Json::as_array)
    {
        let parsed: Vec<VbaModuleDraft> = arr
            .iter()
            .filter_map(|m| {
                Some(VbaModuleDraft {
                    name: m.get("name")?.as_str()?.to_owned(),
                    kind: m.get("kind").and_then(Json::as_str).unwrap_or("standard").to_owned(),
                    source: m.get("source")?.as_str()?.to_owned(),
                })
            })
            .collect();
        if !parsed.is_empty() {
            return parsed;
        }
    }
    vec![default_module_draft()]
}

#[ibis_office_macros::editor_ext(VbaUiExt)]
impl BaseEditor {
    /// 表示 > Visual Basic エディター…: load `ibis_vba` on demand and open the VBE panel.
    pub fn open_vba_editor_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_vba_editor_panel_with_dll(None, window, cx);
    }

    /// Open VBE panel with an optional explicit DLL path (used by scenario tests).
    pub fn open_vba_editor_panel_with_dll(
        &mut self,
        dll_override: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // T32: commit any pending cell/IME edit safely before opening VBE.
        if self.sheet_state().is_some_and(|st| st.cell_edit.is_some()) {
            self.commit_cell_edit(cx);
        }

        let loaded_modules = match with_vba_runtime(self, dll_override.as_ref(), cx, |this, rt, _| {
            Ok(load_workbook_modules_via_rt(this, rt))
        }) {
            Ok(m) => m,
            Err(_) => return,
        };

        let first_src = loaded_modules
            .first()
            .map(|m| m.source.clone())
            .unwrap_or_default();
        let first_proc = extract_runnable_procs(&loaded_modules)
            .into_iter()
            .next()
            .unwrap_or_else(|| "Macro1".to_owned());

        let code_field = cx.new(|cx| TextareaState::new(window, cx).default_value(first_src));
        let proc_field = ShownText::name_input(first_proc, window, cx);
        let breakpoint_field = breakpoint_shown().input(window, cx);
        let watch_field = ShownText::name_input("", window, cx);
        let sqlite_field = ShownText::name_input("", window, cx);

        let state = self.wb_mut();
        state.vba_project_modules = loaded_modules.clone();
        state.panels.vba_macros = None;
        state.panels.vba_editor = Some(VbaEditorPanel {
            modules: loaded_modules,
            active_module: 0,
            code_field: code_field.clone(),
            proc_field,
            breakpoint_field,
            watch_field,
            sqlite_field,
            diagnostics: Vec::new(),
            completions: Vec::new(),
            immediate_output: Vec::new(),
            status_message: String::new(),
            debug: VbaDebugView::default(),
            breakpoints: Vec::new(),
            dll_override,
            debug_session: None,
            dirty: false,
        });
        code_field.update(cx, |f, cx| f.focus(window, cx));
        cx.notify();
    }

    /// 表示 > マクロ…: load `ibis_vba` on demand and open the Macro Runner dialog.
    pub fn open_vba_macros_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_vba_macros_panel_with_dll(None, window, cx);
    }

    /// Open Macro Runner dialog with optional explicit DLL path (used by scenario tests).
    pub fn open_vba_macros_panel_with_dll(
        &mut self,
        dll_override: Option<PathBuf>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sheet_state().is_some_and(|st| st.cell_edit.is_some()) {
            self.commit_cell_edit(cx);
        }

        let loaded_modules = match with_vba_runtime(self, dll_override.as_ref(), cx, |this, rt, _| {
            Ok(load_workbook_modules_via_rt(this, rt))
        }) {
            Ok(m) => m,
            Err(_) => return,
        };

        let procedures = extract_runnable_procs(&loaded_modules);
        let state = self.wb_mut();
        state.vba_project_modules = loaded_modules;
        state.panels.vba_macros = Some(VbaMacrosPanel {
            procedures,
            selected: 0,
            status_message: String::new(),
            dll_override,
        });
        cx.notify();
    }

    /// 表示 > マクロの記録: start or stop macro recording (`T29`).
    pub fn toggle_vba_macro_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle_vba_macro_recording_with_dll(None, window, cx);
    }

    /// Start or stop macro recording with an optional explicit DLL path (used by scenario tests).
    pub fn toggle_vba_macro_recording_with_dll(
        &mut self,
        dll_override: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(rec) = self.wb_mut().vba_recording.take() {
            let eff_dll = rec.dll_override.or(dll_override);
            let req = json!({
                "macro_name": rec.macro_name,
                "actions": rec.actions,
            });
            let generated = with_vba_runtime(self, eff_dll.as_ref(), cx, |_, rt, _| {
                let mut sess = rt.new_session().map_err(|e| e.to_string())?;
                let resp = sess.vbe_record_actions_json(&req).map_err(|e| e.to_string())?;
                let name = resp
                    .get("macro_name")
                    .and_then(Json::as_str)
                    .unwrap_or("Macro1")
                    .to_owned();
                let source = resp
                    .get("source")
                    .and_then(Json::as_str)
                    .unwrap_or("")
                    .to_owned();
                Ok((name, source))
            });
            if let Ok((name, source)) = generated {
                let mod_name = format!("Recorded_{name}");
                let draft = VbaModuleDraft {
                    name: mod_name,
                    kind: "standard".to_owned(),
                    source: source.clone(),
                };
                self.wb_mut().vba_project_modules.push(draft.clone());
                if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                    p.modules.push(draft);
                    p.active_module = p.modules.len() - 1;
                    p.code_field.update(cx, |f, cx| f.set_value(source, window, cx));
                    p.proc_field.update(cx, |f, cx| f.set_value(name, window, cx));
                    p.dirty = true;
                }
                self.show_toast(text("xlsx.vba.record-stopped"), cx);
            }
            cx.notify();
            return;
        }

        if self.read_only {
            self.show_toast(text("xlsx.vba.read-only-blocked"), cx);
            return;
        }
        let next_num = self.wb().vba_project_modules.len() + 1;
        self.wb_mut().vba_recording = Some(VbaRecordingState {
            macro_name: format!("RecordedMacro{next_num}"),
            actions: Vec::new(),
            dll_override,
        });
        self.show_toast(text("xlsx.vba.record-started"), cx);
        cx.notify();
    }

    /// Record executed spreadsheet commands into the active macro recording log (`run_sheet` hook).
    pub(crate) fn record_vba_sheet_commands(&mut self, commands: &[Command]) {
        if self.sheet_state().is_none_or(|s| s.vba_recording.is_none()) {
            return;
        }
        let sheet_name_for = |slide_id: SlideId| -> String {
            crate::vba_bridge::sheet_of_slide(self.presentation(), slide_id).map(|(_, name)| name.to_owned()).unwrap_or_default()
        };

        let mut captured: Vec<Json> = Vec::new();
        for cmd in commands {
            let Command::Sheet(sc) = cmd else { continue };
            match sc {
                SheetCommand::SetCells { sheet, edits } => {
                    let sname = sheet_name_for(*sheet);
                    for edit in edits {
                        let addr = a1_addr(edit.row, edit.column);
                        match &edit.input {
                            CellInput::Value(v) => {
                                let act = match v {
                                    ibis_doc_model::CellValue::Number(n) => json!({
                                        "kind": "set_value",
                                        "sheet": sname,
                                        "address": addr,
                                        "number": n,
                                    }),
                                    ibis_doc_model::CellValue::Bool(b) => json!({
                                        "kind": "set_value",
                                        "sheet": sname,
                                        "address": addr,
                                        "flag": b,
                                    }),
                                    ibis_doc_model::CellValue::Text(t) => json!({
                                        "kind": "set_value",
                                        "sheet": sname,
                                        "address": addr,
                                        "text": t,
                                    }),
                                    _ => json!({
                                        "kind": "set_value",
                                        "sheet": sname,
                                        "address": addr,
                                        "text": "",
                                    }),
                                };
                                captured.push(act);
                            }
                            CellInput::Formula(f) => {
                                captured.push(json!({
                                    "kind": "set_formula",
                                    "sheet": sname,
                                    "address": addr,
                                    "text": f,
                                }));
                            }
                            CellInput::Clear => {
                                captured.push(json!({
                                    "kind": "set_value",
                                    "sheet": sname,
                                    "address": addr,
                                    "text": "",
                                }));
                            }
                        }
                    }
                }
                SheetCommand::SetFormat { sheet, ranges, change } => {
                    let sname = sheet_name_for(*sheet);
                    for r in ranges {
                        let addr = if r.first_row == r.last_row && r.first_column == r.last_column {
                            a1_addr(r.first_row, r.first_column)
                        } else {
                            format!(
                                "{}:{}",
                                a1_addr(r.first_row, r.first_column),
                                a1_addr(r.last_row, r.last_column)
                            )
                        };
                        match change {
                            StyleChange::Bold(b) => captured.push(json!({
                                "kind": "set_bold", "sheet": sname, "address": addr, "flag": b,
                            })),
                            StyleChange::Italic(b) => captured.push(json!({
                                "kind": "set_italic", "sheet": sname, "address": addr, "flag": b,
                            })),
                            StyleChange::Fill(Some(rgb)) => {
                                let v = ((rgb.r() as u32) << 16) | ((rgb.g() as u32) << 8) | (rgb.b() as u32);
                                captured.push(json!({
                                    "kind": "set_fill", "sheet": sname, "address": addr, "rgb": v,
                                }));
                            }
                            StyleChange::Color(rgb) => {
                                let v = ((rgb.r() as u32) << 16) | ((rgb.g() as u32) << 8) | (rgb.b() as u32);
                                captured.push(json!({
                                    "kind": "set_font_color", "sheet": sname, "address": addr, "rgb": v,
                                }));
                            }
                            StyleChange::NumberFormat(nf) => captured.push(json!({
                                "kind": "set_number_format", "sheet": sname, "address": addr, "text": nf,
                            })),
                            _ => {}
                        }
                    }
                }
                SheetCommand::AddSheet { name, .. } => {
                    captured.push(json!({ "kind": "add_sheet", "text": name }));
                }
                SheetCommand::RenameSheet { sheet, name } => {
                    captured.push(json!({
                        "kind": "rename_sheet",
                        "sheet": sheet_name_for(*sheet),
                        "text": name,
                    }));
                }
                _ => {}
            }
        }

        if let Some(rec) = self.sheet_state_mut().and_then(|s| s.vba_recording.as_mut()) {
            for item in captured {
                if rec.actions.len() >= MAX_RECORDED_ACTIONS {
                    break;
                }
                rec.actions.push(item);
            }
        }
    }

    /// Sync the active VBE code input buffer back into `panel.modules[active_module]`.
    pub fn vbe_sync_active_source(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.wb().panels.vba_editor.as_ref() else {
            return;
        };
        let active = p.active_module;
        let current_text = p.code_field.read(cx).value().to_string();
        if let Some(p_mut) = self.wb_mut().panels.vba_editor.as_mut()
            && let Some(m) = p_mut.modules.get_mut(active)
            && m.source != current_text
        {
            m.source = current_text;
            p_mut.dirty = true;
        }
        if let Some(mods) = self.wb().panels.vba_editor.as_ref().map(|p| p.modules.clone()) {
            self.wb_mut().vba_project_modules = mods;
        }
    }

    /// Add a new standard VBA module in VBE (`T27`).
    pub fn vbe_add_module(&mut self, name: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            self.show_toast(text("xlsx.vba.read-only-blocked"), cx);
            return;
        }
        self.vbe_sync_active_source(cx);
        let Some(p) = self.wb_mut().panels.vba_editor.as_mut() else {
            return;
        };
        let mut idx = p.modules.len() + 1;
        let mod_name = name.unwrap_or_else(|| {
            loop {
                let cand = format!("Module{idx}");
                if !p.modules.iter().any(|m| m.name.eq_ignore_ascii_case(&cand)) {
                    break cand;
                }
                idx += 1;
            }
        });
        let initial = format!("Public Sub NewProc{idx}()\n    Debug.Print \"{mod_name}\"\nEnd Sub\n");
        p.modules.push(VbaModuleDraft {
            name: mod_name,
            kind: "standard".to_owned(),
            source: initial.clone(),
        });
        p.active_module = p.modules.len() - 1;
        p.dirty = true;
        let code_field = p.code_field.clone();
        code_field.update(cx, |f, cx| f.set_value(initial, window, cx));
        let mods = self.wb().panels.vba_editor.as_ref().map(|p| p.modules.clone()).unwrap_or_default();
        self.wb_mut().vba_project_modules = mods;
        cx.notify();
    }

    /// Delete the currently selected VBA module in VBE (`T27`, `T33` single-module boundary).
    pub fn vbe_delete_active_module(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            self.show_toast(text("xlsx.vba.read-only-blocked"), cx);
            return;
        }
        self.vbe_sync_active_source(cx);
        let Some(p) = self.wb_mut().panels.vba_editor.as_mut() else {
            return;
        };
        if p.modules.is_empty() {
            return;
        }
        let idx = p.active_module.min(p.modules.len() - 1);
        p.modules.remove(idx);
        p.dirty = true;
        let next_src = if p.modules.is_empty() {
            p.active_module = 0;
            String::new()
        } else {
            p.active_module = idx.min(p.modules.len() - 1);
            p.modules[p.active_module].source.clone()
        };
        let code_field = p.code_field.clone();
        code_field.update(cx, |f, cx| f.set_value(next_src, window, cx));
        let mods = self.wb().panels.vba_editor.as_ref().map(|p| p.modules.clone()).unwrap_or_default();
        self.wb_mut().vba_project_modules = mods;
        cx.notify();
    }

    /// Switch the active module displayed in VBE.
    pub fn vbe_select_module(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.vbe_sync_active_source(cx);
        let Some(p) = self.wb_mut().panels.vba_editor.as_mut() else {
            return;
        };
        if index >= p.modules.len() {
            return;
        }
        p.active_module = index;
        let src = p.modules[index].source.clone();
        let code_field = p.code_field.clone();
        code_field.update(cx, |f, cx| f.set_value(src, window, cx));
        cx.notify();
    }

    /// Run syntax diagnostics on all VBE modules (`T27`).
    pub fn vbe_check_diagnostics(&mut self, cx: &mut Context<Self>) {
        self.vbe_sync_active_source(cx);
        let (mods_json, dll_override) = match self.wb().panels.vba_editor.as_ref() {
            Some(p) => (modules_to_json(&p.modules), p.dll_override.clone()),
            None => return,
        };
        let res = with_vba_runtime(self, dll_override.as_ref(), cx, |_, rt, _| {
            let mut sess = rt.new_session().map_err(|e| e.to_string())?;
            sess.vbe_diagnostics_json(&mods_json).map_err(|e| e.to_string())
        });
        if let Ok(val) = res {
            let diags: Vec<VbaDiagnostic> = val
                .get("diagnostics")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|d| {
                            Some(VbaDiagnostic {
                                module: d.get("module")?.as_str()?.to_owned(),
                                line: d.get("line")?.as_u64()? as usize,
                                column: d.get("column")?.as_u64()? as usize,
                                message: d.get("message")?.as_str()?.to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                p.status_message = if diags.is_empty() {
                    text("xlsx.vba.no-errors").to_string()
                } else {
                    format!(
                        "{}: {}:{} {}",
                        diags[0].module, diags[0].line, diags[0].column, diags[0].message
                    )
                };
                p.diagnostics = diags;
            }
            cx.notify();
        }
    }

    /// Run VBE code completion (including D4 SQLite schema when a DB path is set) and optionally
    /// open the shared `PopupMenu` (`T34`).
    pub fn vbe_request_completions(
        &mut self,
        prefix: Option<String>,
        open_popup_at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.vbe_sync_active_source(cx);
        let (mod_name, source, sqlite_db, mods_json, dll_override) =
            match self.wb().panels.vba_editor.as_ref() {
                Some(p) => {
                    let m = p.modules.get(p.active_module);
                    let db = p.sqlite_field.read(cx).value().trim().to_string();
                    (
                        m.map(|m| m.name.clone()).unwrap_or_default(),
                        m.map(|m| m.source.clone()).unwrap_or_default(),
                        (!db.is_empty()).then_some(db),
                        modules_to_json(&p.modules),
                        p.dll_override.clone(),
                    )
                }
                None => return,
            };
        let wb_path = self.vba_workbook_path();
        let req = json!({
            "module_name": mod_name,
            "source": source,
            "prefix": prefix,
            "sqlite_db_path": sqlite_db,
            "sandbox": vba_bridge::sandbox_config(wb_path, self.read_only, false),
        });
        let res = with_vba_runtime(self, dll_override.as_ref(), cx, |_, rt, _| {
            let mut sess = rt.new_session().map_err(|e| e.to_string())?;
            let _ = sess.load_modules_json(&mods_json);
            sess.vbe_complete_json(&req).map_err(|e| e.to_string())
        });
        if let Ok(val) = res {
            let items: Vec<VbaCompletion> = val
                .get("items")
                .and_then(Json::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|it| {
                            Some(VbaCompletion {
                                label: it.get("label")?.as_str()?.to_owned(),
                                kind: it.get("kind")?.as_str()?.to_owned(),
                                detail: it.get("detail").and_then(Json::as_str).unwrap_or("").to_owned(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let sqlite_err = val
                .get("sqlite_error")
                .and_then(Json::as_str)
                .map(str::to_owned);
            if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                p.completions = items.clone();
                if let Some(err) = sqlite_err {
                    p.status_message = err;
                }
            }
            if let Some(pos) = open_popup_at {
                let entries: Vec<MenuEntry> = items
                    .into_iter()
                    .take(16)
                    .map(|it| {
                        let insert_txt = it.label.clone();
                        MenuItem::new("vba.complete", it.label)
                            .on(move |this, win, cx| {
                                if let Some(p) = this.wb().panels.vba_editor.as_ref() {
                                    let cf = p.code_field.clone();
                                    let cur = cf.read(cx).value().to_string();
                                    cf.update(cx, |f, cx| {
                                        f.set_value(format!("{cur}{insert_txt}"), win, cx);
                                    });
                                }
                                this.vbe_sync_active_source(cx);
                                cx.notify();
                            })
                            .into()
                    })
                    .collect();
                if !entries.is_empty() {
                    self.open_popup_entries(entries, pos, window, cx);
                }
            }
            cx.notify();
        }
    }

    /// Execute the selected procedure from VBE (`T27`, single-Undo `T15`, IME-safe `T32`).
    pub fn vbe_run_active_procedure(&mut self, cx: &mut Context<Self>) {
        if self.vba_run_refused(cx) {
            return;
        }
        self.vbe_sync_active_source(cx);
        let (mods_json, proc_name, dll_override) = match self.wb().panels.vba_editor.as_ref() {
            Some(p) => (
                modules_to_json(&p.modules),
                p.proc_field.read(cx).value().trim().to_string(),
                p.dll_override.clone(),
            ),
            None => return,
        };
        let proc_target = if proc_name.is_empty() {
            extract_runnable_procs(
                &self
                    .wb()
                    .panels
                    .vba_editor
                    .as_ref()
                    .map(|p| p.modules.clone())
                    .unwrap_or_default(),
            )
            .into_iter()
            .next()
            .unwrap_or_default()
        } else {
            proc_name
        };

        let res = with_vba_runtime(self, dll_override.as_ref(), cx, |this, rt, cx| {
            vba_bridge::run_macro_in_editor(
                this,
                rt,
                None,
                Some(&mods_json),
                "proc",
                &proc_target,
                cx,
            )
            .map_err(|e| e.to_string())
        });
        match res {
            Ok(outcome) => {
                if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                    p.immediate_output = outcome.immediate_output;
                    p.diagnostics.clear();
                    p.status_message = if outcome.value_text.is_empty() {
                        format!("OK ({} mutations)", outcome.mutations_applied)
                    } else {
                        outcome.value_text
                    };
                }
            }
            Err(err) => {
                if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                    p.status_message = err;
                }
                self.vbe_check_diagnostics(cx);
            }
        }
        cx.notify();
    }

    /// The list's ［実行］: the macro chosen there.
    pub fn vba_run_selected_macro(&mut self, cx: &mut Context<Self>) {
        if self.vba_run_refused(cx) {
            return;
        }
        let (proc_name, dll_override) = match self.wb().panels.vba_macros.as_ref() {
            Some(mp) => (
                mp.procedures.get(mp.selected).cloned().unwrap_or_default(),
                mp.dll_override.clone(),
            ),
            None => return,
        };
        let mods_json = modules_to_json(&self.wb().vba_project_modules);
        let res = with_vba_runtime(self, dll_override.as_ref(), cx, |this, rt, cx| {
            vba_bridge::run_macro_in_editor(
                this,
                rt,
                None,
                Some(&mods_json),
                "proc",
                &proc_name,
                cx,
            )
            .map_err(|e| e.to_string())
        });
        if let Some(mp) = self.wb_mut().panels.vba_macros.as_mut() {
            mp.status_message = match res {
                Ok(out) => format!("OK ({} mutations)", out.mutations_applied),
                Err(e) => e,
            };
        }
        cx.notify();
    }

    /// Whether a macro is not to be run because the workbook's are disabled; said in a message, with the bar that enables them shown (another bar, a signature's, may stand in its place).
    fn vba_run_refused(&mut self, cx: &mut Context<Self>) -> bool {
        if !vba_bridge::macros_are_disabled(self) {
            return false;
        }
        self.infobar_forced = Some(crate::shell::infobar::InfoBarKind::VbaMacrosDisabled);
        self.show_alert(text("xlsx.infobar.vba.title"), vba_bridge::disabled_message().into(), cx);
        true
    }

    /// Start live debugging from VBE (`T28`).
    pub fn vbe_debug_start(&mut self, start_paused: bool, cx: &mut Context<Self>) {
        if self.vba_run_refused(cx) {
            return;
        }
        self.vbe_sync_active_source(cx);
        let (mods_json, proc_name, bp_line_str, bps_existing, active_mod_name, dll_override) =
            match self.wb().panels.vba_editor.as_ref() {
                Some(p) => (
                    modules_to_json(&p.modules),
                    p.proc_field.read(cx).value().trim().to_string(),
                    p.breakpoint_field.read(cx).value().trim().to_string(),
                    p.breakpoints.clone(),
                    p.modules
                        .get(p.active_module)
                        .map(|m| m.name.clone())
                        .unwrap_or_else(|| "Module1".to_owned()),
                    p.dll_override.clone(),
                ),
                None => return,
            };

        let mut breakpoints: Vec<Json> = bps_existing
            .iter()
            .map(|(m, l)| json!({ "module": m, "line": l }))
            .collect();
        if let Typed::Value(line) = breakpoint_shown().resolve(&bp_line_str)
            && line >= 1.0
        {
            breakpoints.push(json!({ "module": active_mod_name, "line": line as usize }));
        }

        let snapshot = vba_bridge::snapshot_from_editor(self);
        let wb_path = self.vba_workbook_path();
        let req = json!({
            "proc_name": proc_name,
            "breakpoints": breakpoints,
            "start_paused": start_paused,
            "snapshot": snapshot,
            "sandbox": vba_bridge::sandbox_config(
                wb_path,
                self.read_only,
                self.sheet_state().is_some_and(|st| st.vba_external_adodb_approved),
            ),
        });

        let res: Result<(OwnedVbaSession, Json), String> = match dll_override.as_ref() {
            Some(path) => match vba_loader::load_for_editor_or_alert(self, Some(path.as_path()), cx) {
                Ok(Some(rt)) => OwnedVbaSession::from_owned(rt)
                    .map_err(|e| e.to_string())
                    .and_then(|mut sess| {
                        sess.load_modules_json(&mods_json).map_err(|e| e.to_string())?;
                        let state = sess.vbe_debug_start_json(&req).map_err(|e| e.to_string())?;
                        Ok((sess, state))
                    }),
                Ok(None) => Err("VBA runtime unavailable".to_owned()),
                Err(e) => Err(e.to_string()),
            },
            None => match vba_loader::load_default() {
                Ok(rt) => OwnedVbaSession::from_static(rt)
                    .map_err(|e| e.to_string())
                    .and_then(|mut sess| {
                        sess.load_modules_json(&mods_json).map_err(|e| e.to_string())?;
                        let state = sess.vbe_debug_start_json(&req).map_err(|e| e.to_string())?;
                        Ok((sess, state))
                    }),
                Err(e) => {
                    let (title, body) = vba_loader::alert_for_load_error(&e);
                    self.show_alert(title.into(), body.into(), cx);
                    Err(e.to_string())
                }
            },
        };

        match res {
            Ok((sess, state)) => {
                if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                    apply_debug_state_json(&mut p.debug, &state);
                    p.debug_session = if p.debug.active { Some(sess) } else { None };
                    if let Some(out) = state.get("immediate_output").and_then(Json::as_array) {
                        let lines: Vec<String> = out
                            .iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect();
                        if !lines.is_empty() {
                            p.immediate_output = lines;
                        }
                    }
                }
            }
            Err(err) => {
                if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                    p.debug.active = false;
                    p.debug.error = Some(err.clone());
                    p.status_message = err;
                }
            }
        }
        cx.notify();
    }

    /// Step / continue / stop an active live debugging session (`T28`).
    pub fn vbe_debug_step(&mut self, action: &str, cx: &mut Context<Self>) {
        let Some(p) = self.wb_mut().panels.vba_editor.as_mut() else {
            return;
        };
        let Some(sess) = p.debug_session.as_mut() else {
            return;
        };
        let req = json!({ "action": action });
        match sess.vbe_debug_step_json(&req) {
            Ok(state) => {
                apply_debug_state_json(&mut p.debug, &state);
                if !p.debug.active {
                    p.debug_session = None;
                }
                if let Some(out) = state.get("immediate_output").and_then(Json::as_array) {
                    let lines: Vec<String> = out
                        .iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect();
                    if !lines.is_empty() {
                        p.immediate_output = lines;
                    }
                }
            }
            Err(err) => {
                p.debug.active = false;
                p.debug.error = Some(err.to_string());
                p.debug_session = None;
            }
        }
        cx.notify();
    }

    /// Evaluate a read-only watch expression in the paused debugger frame (`T28`).
    pub fn vbe_debug_eval(&mut self, expr_override: Option<&str>, cx: &mut Context<Self>) -> Result<String, String> {
        let expr = match expr_override {
            Some(s) => s.to_owned(),
            None => self
                .wb()
                .panels
                .vba_editor
                .as_ref()
                .map(|p| p.watch_field.read(cx).value().trim().to_string())
                .unwrap_or_default(),
        };
        let Some(p) = self.wb_mut().panels.vba_editor.as_mut() else {
            return Err("VBE editor is closed".to_owned());
        };
        let Some(sess) = p.debug_session.as_mut() else {
            return Err("debugger is not paused".to_owned());
        };
        let req = json!({ "expr": expr });
        let resp = sess.vbe_debug_eval_json(&req).map_err(|e| e.to_string())?;
        let ok = resp.get("ok").and_then(Json::as_bool).unwrap_or(false);
        if ok {
            let val = resp.get("value").and_then(Json::as_str).unwrap_or("").to_owned();
            p.debug.last_eval = Some(val.clone());
            p.debug.error = None;
            cx.notify();
            Ok(val)
        } else {
            let err = resp
                .get("error")
                .and_then(Json::as_str)
                .unwrap_or("evaluation rejected")
                .to_owned();
            p.debug.error = Some(err.clone());
            cx.notify();
            Err(err)
        }
    }

    /// Serialize VBE modules into `vbaProject.bin` and update `self.source` so saving produces a
    /// complete `.xlsm` package (`T30`, `T33` read-only guard).
    pub fn vbe_save_project_to_workbook(&mut self, cx: &mut Context<Self>) -> Result<bool, String> {
        if self.read_only {
            let msg = text("xlsx.vba.read-only-blocked").to_string();
            if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
                p.status_message = msg.clone();
            }
            self.show_toast(text("xlsx.vba.read-only-blocked"), cx);
            cx.notify();
            return Err(msg);
        }
        self.vbe_sync_active_source(cx);
        let (mods_json, dll_override) = match self.wb().panels.vba_editor.as_ref() {
            Some(p) => (modules_to_json(&p.modules), p.dll_override.clone()),
            None => (modules_to_json(&self.wb().vba_project_modules), None),
        };
        let vba_bin = with_vba_runtime(self, dll_override.as_ref(), cx, |_, rt, _| {
            let mut sess = rt.new_session().map_err(|e| e.to_string())?;
            sess.vbe_write_project_bin(Some(&mods_json))
                .map_err(|e| e.to_string())
        })?;

        let was_xlsm = self
            .source
            .as_deref()
            .is_some_and(|src| src.has_vba_project());
        if let Some(src) = self.source.as_deref() {
            let updated = src
                .with_vba_project(vba_bin)
                .map_err(|e| format!("failed to embed vbaProject.bin: {e}"))?;
            self.source = Some(std::sync::Arc::new(updated));
        }
        // The project of a book that had none is the user's own: its macros go on running.
        if !was_xlsm && let Some(st) = self.sheet_state_mut() {
            st.vba_macros_enabled = true;
        }
        let needs_xlsm_guidance = !was_xlsm;
        if let Some(p) = self.wb_mut().panels.vba_editor.as_mut() {
            p.dirty = false;
            p.status_message = if needs_xlsm_guidance {
                text("xlsx.vba.save-as-xlsm-notice").to_string()
            } else {
                text("xlsx.vba.project-saved").to_string()
            };
        }
        if needs_xlsm_guidance {
            self.show_toast(text("xlsx.vba.save-as-xlsm-notice"), cx);
        } else {
            self.show_toast(text("xlsx.vba.project-saved"), cx);
        }
        cx.notify();
        Ok(needs_xlsm_guidance)
    }

    /// Open a Live UserForm dialog (`T16`) backed by `ibis_vba.dll` lifecycle & `ControlSource` sync.
    pub fn open_vba_userform_panel(
        &mut self,
        form_name: String,
        modal: bool,
        cancel_query_close: bool,
        mut controls: Vec<VbaUserFormControl>,
        dll_override: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let initial_specs: Vec<Json> = controls.iter().map(control_to_json).collect();
        let snapshot = vba_bridge::snapshot_from_editor(self);
        let req = json!({
            "form_name": form_name,
            "modal": modal,
            "cancel_query_close": cancel_query_close,
            "controls": initial_specs,
            "actions": [],
            "snapshot": snapshot,
        });
        let resp = with_vba_runtime(self, dll_override.as_ref(), cx, |_, rt, _| {
            let mut sess = rt.new_session().map_err(|e| e.to_string())?;
            sess.vbe_userform_run_json(&req).map_err(|e| e.to_string())
        });
        let mut events = Vec::new();
        if let Ok(val) = resp {
            if let Some(ev) = val.get("events").and_then(Json::as_array) {
                events = ev
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
            }
            if let Some(arr) = val.get("controls").and_then(Json::as_array) {
                for (ctrl, j) in controls.iter_mut().zip(arr.iter()) {
                    if let Some(v) = j.get("value").and_then(Json::as_str) {
                        ctrl.value = v.to_owned();
                    }
                    if let Some(b) = j.get("checked").and_then(Json::as_bool) {
                        ctrl.checked = b;
                    }
                    if let Some(n) = j.get("numeric_value").and_then(Json::as_i64) {
                        ctrl.numeric_value = n;
                    }
                    if let Some(idx) = j.get("selected_index").and_then(Json::as_i64) {
                        ctrl.selected_index = idx as i32;
                    }
                }
            }
        }
        for ctrl in &mut controls {
            if ctrl.kind.eq_ignore_ascii_case("TextBox") || ctrl.kind.eq_ignore_ascii_case("RefEdit") {
                let init = ctrl.value.clone();
                ctrl.text_input = Some(ShownText::name_input(init, window, cx));
            }
        }
        self.wb_mut().panels.vba_userform = Some(VbaUserFormPanel {
            form_name,
            modal,
            cancel_query_close,
            visible: true,
            unloaded: false,
            controls,
            events,
            dll_override,
        });
        cx.notify();
    }

    /// Dispatch a UserForm event (`set_value`/`toggle`/`select_index`/`spin`/`scroll`/`click`/`hide`/`close`/`unload`)
    /// through `ibis_vba.dll` and commit any 2-way `ControlSource` mutations atomically (`T16`).
    pub fn vba_userform_dispatch_action(&mut self, action: Json, cx: &mut Context<Self>) {
        let Some(p) = self.wb().panels.vba_userform.as_ref() else {
            return;
        };
        let specs: Vec<Json> = p
            .controls
            .iter()
            .map(|c| {
                let mut j = control_to_json(c);
                if let Some(ref inp) = c.text_input {
                    j["value"] = Json::String(inp.read(cx).value().to_string());
                }
                j
            })
            .collect();
        let form_name = p.form_name.clone();
        let modal = p.modal;
        let cancel_qc = p.cancel_query_close;
        let dll_override = p.dll_override.clone();

        let snapshot = vba_bridge::snapshot_from_editor(self);
        let req = json!({
            "form_name": form_name,
            "modal": modal,
            "cancel_query_close": cancel_qc,
            "controls": specs,
            "actions": [action],
            "snapshot": snapshot,
        });
        let res = with_vba_runtime(self, dll_override.as_ref(), cx, |_, rt, _| {
            let mut sess = rt.new_session().map_err(|e| e.to_string())?;
            sess.vbe_userform_run_json(&req).map_err(|e| e.to_string())
        });
        if let Ok(val) = res {
            if let Some(muts) = val.get("mutations").and_then(Json::as_array)
                && !muts.is_empty()
                && let Ok(batch_bytes) = serde_json::to_vec(muts)
            {
                // Nothing was applied: said as a macro that was refused is.
                if let Err(err) = vba_bridge::apply_mutations_atomic(self, &batch_bytes, cx) {
                    self.show_alert(text("xlsx.vba.macros-title"), err.into(), cx);
                }
            }
            if let Some(p_mut) = self.wb_mut().panels.vba_userform.as_mut() {
                if let Some(ev) = val.get("events").and_then(Json::as_array) {
                    for e in ev.iter().skip(2).filter_map(Json::as_str) {
                        p_mut.events.push(e.to_owned());
                    }
                }
                if let Some(arr) = val.get("controls").and_then(Json::as_array) {
                    for (ctrl, j) in p_mut.controls.iter_mut().zip(arr.iter()) {
                        if let Some(v) = j.get("value").and_then(Json::as_str) {
                            ctrl.value = v.to_owned();
                        }
                        if let Some(b) = j.get("checked").and_then(Json::as_bool) {
                            ctrl.checked = b;
                        }
                        if let Some(n) = j.get("numeric_value").and_then(Json::as_i64) {
                            ctrl.numeric_value = n;
                        }
                        if let Some(idx) = j.get("selected_index").and_then(Json::as_i64) {
                            ctrl.selected_index = idx as i32;
                        }
                    }
                }
                p_mut.visible = val.get("visible").and_then(Json::as_bool).unwrap_or(true);
                p_mut.unloaded = val.get("unloaded").and_then(Json::as_bool).unwrap_or(false);
            }
            if self.wb().panels.vba_userform.as_ref().is_some_and(|p| p.unloaded) {
                self.close_dialog_deferred(cx);
            }
            cx.notify();
        }
    }

    /// Open VBE module actions context menu via the shared `PopupMenu` (`T34` common contract).
    pub fn open_vbe_actions_popup(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let entries: Vec<MenuEntry> = vec![
            MenuItem::new("vba.action.add-module", text("xlsx.vba.add-module"))
                .on(|this, win, cx| this.vbe_add_module(None, win, cx))
                .into(),
            MenuItem::new("vba.action.delete-module", text("xlsx.vba.delete-module"))
                .on(|this, win, cx| this.vbe_delete_active_module(win, cx))
                .into(),
            MenuItem::new("vba.action.complete", text("xlsx.vba.complete"))
                .on(move |this, win, cx| {
                    this.vbe_request_completions(None, Some(position), win, cx);
                })
                .into(),
            MenuItem::new("vba.action.save-project", text("xlsx.vba.save-project"))
                .on(|this, _win, cx| {
                    let _ = this.vbe_save_project_to_workbook(cx);
                })
                .into(),
        ];
        self.open_popup_entries(entries, position, window, cx);
    }

    fn vba_workbook_path(&self) -> Option<String> {
        #[cfg(not(target_family = "wasm"))]
        {
            self.path
                .as_deref()
                .map(|p| p.to_string_lossy().into_owned())
        }
        #[cfg(target_family = "wasm")]
        {
            None
        }
    }

    /// Render the VBE modal panel (`*_row` + `ActionBar` + `PopupMenu`, `uiDesignRule.md` & `T35`).
    pub fn vba_editor_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.wb().panels.vba_editor.as_ref()?;
        let active_name = p
            .modules
            .get(p.active_module)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| text("xlsx.vba.no-macros").to_string());
        let mod_entries: Vec<MenuEntry> = p
            .modules
            .iter()
            .enumerate()
            .map(|(idx, m)| {
                MenuItem::new("vba.module-select", m.name.clone())
                    .on(move |this, win, cx| this.vbe_select_module(idx, win, cx))
                    .into()
            })
            .collect();
        let code_field = p.code_field.clone();
        let proc_field = p.proc_field.clone();
        let bp_field = p.breakpoint_field.clone();
        let watch_field = p.watch_field.clone();
        let sqlite_field = p.sqlite_field.clone();
        let diagnostics = p.diagnostics.clone();
        let immediate = p.immediate_output.clone();
        let status_msg = p.status_message.clone();
        let dbg = p.debug.clone();
        let read_only = self.read_only;

        let owner = cx.weak_entity();
        let mod_dropdown = Dropdown::with_button(
            "vba-module-dropdown",
            dropdown_button("vba-module-dropdown-btn", active_name),
            mod_entries,
            true,
            0,
            &owner,
        );

        let mut body = v_flex()
            .gap_2()
            .child(dropdown_row(text("xlsx.vba.module"), mod_dropdown))
            .child(control_row(
                text("xlsx.vba.module-actions"),
                action_button("vba-module-actions-btn")
                    .label(text("xlsx.vba.module-actions"))
                    .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                        this.open_vbe_actions_popup(ev.position(), window, cx);
                    })),
            ))
            .child(
                control_row(
                    text("xlsx.vba.code"),
                    text_area_field(&code_field).tab_indents(),
                )
                .stacked(),
            )
            .child(text_field_row(
                text("xlsx.vba.procedure"),
                text_field(&proc_field).full_width(),
            ))
            .child(text_field_row(
                text("xlsx.vba.sqlite-db"),
                text_field(&sqlite_field).full_width(),
            ))
            .child(div().mt_1().child(section_heading(text("xlsx.vba.debug-start"))))
            .child(text_field_row(
                text("xlsx.vba.debug-breakpoint"),
                text_field(&bp_field),
            ))
            .child(control_row(
                text("xlsx.vba.debug-start"),
                action_button("vba-debug-start-btn")
                    .label(text("xlsx.vba.debug-start"))
                    .on_click(cx.listener(|this, _, _, cx| this.vbe_debug_start(false, cx))),
            ))
            .child(text_field_row(
                text("xlsx.vba.debug-watch"),
                text_field(&watch_field).full_width(),
            ))
            .child(control_row(
                text("xlsx.vba.debug-eval"),
                action_button("vba-debug-eval-btn")
                    .label(text("xlsx.vba.debug-eval"))
                    .disabled(!dbg.active)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let _ = this.vbe_debug_eval(None, cx);
                    })),
            ));

        if dbg.active {
            body = body
                .child(control_row(
                    text("xlsx.vba.debug-step-in"),
                    action_button("vba-debug-step-in-btn")
                        .label(text("xlsx.vba.debug-step-in"))
                        .on_click(cx.listener(|this, _, _, cx| this.vbe_debug_step("step_in", cx))),
                ))
                .child(control_row(
                    text("xlsx.vba.debug-step-over"),
                    action_button("vba-debug-step-over-btn")
                        .label(text("xlsx.vba.debug-step-over"))
                        .on_click(cx.listener(|this, _, _, cx| this.vbe_debug_step("step_over", cx))),
                ))
                .child(control_row(
                    text("xlsx.vba.debug-continue"),
                    action_button("vba-debug-continue-btn")
                        .label(text("xlsx.vba.debug-continue"))
                        .on_click(cx.listener(|this, _, _, cx| this.vbe_debug_step("continue", cx))),
                ))
                .child(control_row(
                    text("xlsx.vba.debug-stop"),
                    action_button("vba-debug-stop-btn")
                        .label(text("xlsx.vba.debug-stop"))
                        .on_click(cx.listener(|this, _, _, cx| this.vbe_debug_step("stop", cx))),
                ));
            let loc_summary = format!(
                "{}:{} ({})",
                dbg.module.as_deref().unwrap_or(""),
                dbg.line.unwrap_or(0),
                dbg.procedure.as_deref().unwrap_or("")
            );
            body = body.child(panel_note(SharedString::from(loc_summary)));
            if !dbg.locals.is_empty() {
                let locals_text = dbg
                    .locals
                    .iter()
                    .map(|(k, v)| format!("{k} = {v}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                body = body.child(panel_note(SharedString::from(format!(
                    "{}: {locals_text}",
                    text("xlsx.vba.debug-locals")
                ))));
            }
        }
        if let Some(ref eval_val) = dbg.last_eval {
            body = body.child(panel_note(SharedString::from(format!("= {eval_val}"))));
        }
        if let Some(ref derr) = dbg.error {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(SharedString::from(derr.clone())),
            );
        }
        if !diagnostics.is_empty() {
            body = body.child(section_heading(text("xlsx.vba.diagnostics")));
            for d in &diagnostics {
                body = body.child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().danger)
                        .child(SharedString::from(format!(
                            "{}:{}:{} {}",
                            d.module, d.line, d.column, d.message
                        ))),
                );
            }
        }
        if !immediate.is_empty() {
            body = body.child(section_heading(text("xlsx.vba.immediate")));
            body = body.child(panel_note(SharedString::from(immediate.join("\n"))));
        }
        if !status_msg.is_empty() {
            body = body.child(panel_note(SharedString::from(status_msg)));
        }

        let mut footer = action_bar();
        footer = footer.action(
            ActionDefinition::new("vba-run-btn", "", ActionButtonKind::Primary)
                .label(text("xlsx.vba.run"))
                .on_click(cx.listener(|this, _, _, cx| this.vbe_run_active_procedure(cx))),
        );
        footer = footer.action(
            ActionDefinition::new("vba-save-btn", "", ActionButtonKind::Normal)
                .label(text("xlsx.vba.save-project"))
                .disabled(read_only)
                .on_click(cx.listener(|this, _, _, cx| {
                    let _ = this.vbe_save_project_to_workbook(cx);
                })),
        );
        footer = footer.action(
            ActionDefinition::new("vba-close-btn", "", ActionButtonKind::Normal)
                .label(text("_shell.close"))
                .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
        );

        Some(SidebarPanel::with_footer(
            text("xlsx.vba.editor-title"),
            body.into_any_element(),
            footer,
        ))
    }

    /// Render the Macros Runner modal dialog (`*_row` + `ActionBar`, `uiDesignRule.md`).
    pub fn vba_macros_panel(&mut self, cx: &mut Context<Self>) -> Option<SidebarPanel> {
        let p = self.wb().panels.vba_macros.as_ref()?;
        let selected_label = p
            .procedures
            .get(p.selected)
            .cloned()
            .unwrap_or_else(|| text("xlsx.vba.no-macros").to_string());
        let has_procs = !p.procedures.is_empty();
        let status_msg = p.status_message.clone();
        let entries: Vec<MenuEntry> = p
            .procedures
            .iter()
            .enumerate()
            .map(|(idx, name)| {
                MenuItem::new("vba.macro-select", name.clone())
                    .on(move |this, _, cx| {
                        if let Some(mp) = this.wb_mut().panels.vba_macros.as_mut() {
                            mp.selected = idx;
                        }
                        cx.notify();
                    })
                    .into()
            })
            .collect();
        let owner = cx.weak_entity();
        let proc_dropdown = Dropdown::with_button(
            "vba-macros-dropdown",
            dropdown_button("vba-macros-dropdown-btn", selected_label).disabled(!has_procs),
            entries,
            true,
            0,
            &owner,
        );

        let mut body = v_flex()
            .gap_2()
            .child(dropdown_row(text("xlsx.vba.procedure"), proc_dropdown));
        if !status_msg.is_empty() {
            body = body.child(panel_note(SharedString::from(status_msg)));
        }

        let mut footer = action_bar();
        footer = footer.action(
            ActionDefinition::new("vba-macros-run-btn", "", ActionButtonKind::Primary)
                .label(text("xlsx.vba.run"))
                .disabled(!has_procs)
                .on_click(cx.listener(|this, _, _, cx| this.vba_run_selected_macro(cx))),
        );
        footer = footer.action(
            ActionDefinition::new("vba-macros-edit-btn", "", ActionButtonKind::Normal)
                .label(text("xlsx.open-vba-editor"))
                .on_click(cx.listener(|this, _, window, cx| {
                    let dll = this
                        .wb()
                        .panels
                        .vba_macros
                        .as_ref()
                        .and_then(|mp| mp.dll_override.clone());
                    this.close_dialog(window, cx);
                    this.open_vba_editor_panel_with_dll(dll, window, cx);
                })),
        );
        footer = footer.action(
            ActionDefinition::new("vba-macros-close-btn", "", ActionButtonKind::Normal)
                .label(text("_shell.close"))
                .on_click(cx.listener(|this, _, window, cx| this.close_dialog(window, cx))),
        );

        Some(SidebarPanel::with_footer(
            text("xlsx.vba.macros-title"),
            body.into_any_element(),
            footer,
        ))
    }

    /// Render an active Live UserForm (`*_row` + `ActionBar`, modal or modeless, `T16`).
    pub fn vba_userform_panel(&mut self, cx: &mut Context<Self>) -> Option<(SidebarPanel, bool)> {
        let p = self.wb().panels.vba_userform.as_ref()?;
        if !p.visible || p.unloaded {
            return None;
        }
        let modal = p.modal;
        let title = if p.form_name.is_empty() {
            text("xlsx.vba.userform-title").to_string()
        } else {
            p.form_name.clone()
        };
        let controls = p.controls.clone();
        let owner = cx.weak_entity();
        let mut body = v_flex().gap_2();

        for (idx, ctrl) in controls.iter().enumerate() {
            let label = if ctrl.caption.is_empty() {
                ctrl.name.clone()
            } else {
                ctrl.caption.clone()
            };
            let cname = ctrl.name.clone();
            match ctrl.kind.as_str() {
                "TextBox" | "RefEdit" => {
                    if let Some(ref inp) = ctrl.text_input {
                        body = body.child(text_field_row(
                            SharedString::from(label),
                            text_field(inp).full_width(),
                        ));
                    }
                }
                "CheckBox" | "OptionButton" => {
                    let checked = ctrl.checked;
                    body = body.child(checkbox_row(
                        "",
                        [checkbox_button(
                            SharedString::from(format!("uf-chk-{idx}")),
                            SharedString::from(label),
                            checked,
                            false,
                            cx.listener(move |this, _, _, cx| {
                                this.vba_userform_dispatch_action(
                                    json!({ "action": "toggle", "control": cname }),
                                    cx,
                                );
                            }),
                        )
                        .into_any_element()],
                    ));
                }
                "ComboBox" | "ListBox" | "MultiPage" | "TabStrip" => {
                    let cur = ctrl
                        .items
                        .get(ctrl.selected_index.max(0) as usize)
                        .cloned()
                        .unwrap_or_else(|| ctrl.value.clone());
                    let entries: Vec<MenuEntry> = ctrl
                        .items
                        .iter()
                        .enumerate()
                        .map(|(item_idx, item_lbl)| {
                            let c2 = cname.clone();
                            MenuItem::new("vba.userform-item", item_lbl.clone())
                                .on(move |this, _, cx| {
                                    this.vba_userform_dispatch_action(
                                        json!({
                                            "action": "select_index",
                                            "control": c2,
                                            "index": item_idx as i32,
                                        }),
                                        cx,
                                    );
                                })
                                .into()
                        })
                        .collect();
                    let dd = Dropdown::with_button(
                        "vba-userform-dropdown",
                        dropdown_button(SharedString::from(format!("uf-dd-btn-{idx}")), cur),
                        entries,
                        true,
                        0,
                        &owner,
                    );
                    body = body.child(dropdown_row(SharedString::from(label), dd));
                }
                "CommandButton" => {
                    body = body.child(control_row(
                        "",
                        action_button(SharedString::from(format!("uf-cmd-{idx}")))
                            .label(SharedString::from(label))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.vba_userform_dispatch_action(
                                    json!({ "action": "click", "control": cname }),
                                    cx,
                                );
                            })),
                    ));
                }
                "SpinButton" | "ScrollBar" => {
                    let val_label = format!("{label}: {}", ctrl.numeric_value);
                    body = body.child(control_row(
                        SharedString::from(val_label),
                        action_button(SharedString::from(format!("uf-spin-{idx}")))
                            .label("+1")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.vba_userform_dispatch_action(
                                    json!({ "action": "spin", "control": cname, "delta": 1 }),
                                    cx,
                                );
                            })),
                    ));
                }
                _ => {
                    // Image or label control
                    body = body.child(panel_note(SharedString::from(format!(
                        "{label}: {}",
                        ctrl.value
                    ))));
                }
            }
        }

        let mut footer = action_bar();
        footer = footer.action(
            ActionDefinition::new("uf-close-btn", "", ActionButtonKind::Normal)
                .label(text("_shell.close"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.vba_userform_dispatch_action(
                        json!({ "action": "close", "close_mode": 0 }),
                        cx,
                    );
                })),
        );
        Some((
            SidebarPanel::with_footer(SharedString::from(title), body.into_any_element(), footer),
            modal,
        ))
    }
}

fn control_to_json(c: &VbaUserFormControl) -> Json {
    json!({
        "name": c.name,
        "kind": c.kind,
        "caption": c.caption,
        "value": c.value,
        "checked": c.checked,
        "numeric_value": c.numeric_value,
        "min": c.min,
        "max": c.max,
        "items": c.items,
        "selected_index": c.selected_index,
        "control_source": c.control_source,
        "group_name": c.group_name,
    })
}

fn apply_debug_state_json(dst: &mut VbaDebugView, state: &Json) {
    let status = state
        .get("status")
        .and_then(Json::as_str)
        .unwrap_or("stopped")
        .to_owned();
    dst.active = status == "paused";
    dst.status = status;
    dst.module = state.get("module").and_then(Json::as_str).map(str::to_owned);
    dst.procedure = state
        .get("procedure")
        .and_then(Json::as_str)
        .map(str::to_owned);
    dst.line = state.get("line").and_then(Json::as_u64).map(|n| n as usize);
    dst.locals = state
        .get("locals")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|l| {
                    Some((
                        l.get("name")?.as_str()?.to_owned(),
                        l.get("value")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    dst.call_stack = state
        .get("call_stack")
        .and_then(Json::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|f| {
                    let m = f.get("module").and_then(Json::as_str).unwrap_or("");
                    let p = f.get("procedure").and_then(Json::as_str).unwrap_or("");
                    Some(format!("{m}.{p}"))
                })
                .collect()
        })
        .unwrap_or_default();
    dst.error = state.get("error").and_then(Json::as_str).map(str::to_owned);
}
