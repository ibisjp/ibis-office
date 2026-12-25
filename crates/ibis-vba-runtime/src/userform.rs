// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! UserForm lifecycle & 12-control runtime engine inside `ibis_vba.dll`
//! (GitHub issue #252 T16 / R08 / R16).
//!
//! Supports modal & modeless modes, `Show`/`Hide`/`Unload`, all 12 standard MSForms controls
//! (`TextBox`, `ComboBox`, `ListBox`, `CheckBox`, `OptionButton`, `CommandButton`, `SpinButton`,
//! `ScrollBar`, `MultiPage`, `TabStrip`, `Image`, `RefEdit`), `ControlSource` 2-way cell binding
//! against `WorkbookSnapshot` / `HostMutation`, and exact event ordering:
//! `UserForm_Initialize` -> `UserForm_Activate` -> control events -> `UserForm_QueryClose(Cancel, CloseMode)`
//! -> `UserForm_Terminate`.

use serde::{Deserialize, Serialize};

use crate::excel_calc::parse_a1_range;
use crate::protocol::{CellValJson, HostMutation, WorkbookSnapshot};

const MAX_FORM_CONTROLS: usize = 256;
const MAX_FORM_ACTIONS: usize = 512;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct UserFormControlSpec {
    pub(crate) name: String,
    /// `"TextBox"` | `"ComboBox"` | `"ListBox"` | `"CheckBox"` | `"OptionButton"`
    /// | `"CommandButton"` | `"SpinButton"` | `"ScrollBar"` | `"MultiPage"` | `"TabStrip"`
    /// | `"Image"` | `"RefEdit"`
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) caption: String,
    #[serde(default)]
    pub(crate) value: String,
    #[serde(default)]
    pub(crate) checked: bool,
    #[serde(default)]
    pub(crate) numeric_value: i64,
    #[serde(default)]
    pub(crate) min: i64,
    #[serde(default = "default_max")]
    pub(crate) max: i64,
    #[serde(default)]
    pub(crate) items: Vec<String>,
    #[serde(default)]
    pub(crate) selected_index: i32,
    #[serde(default)]
    pub(crate) control_source: Option<String>,
    #[serde(default)]
    pub(crate) group_name: Option<String>,
    #[serde(default)]
    pub(crate) image_path: Option<String>,
}

fn default_max() -> i64 {
    100
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct UserFormEventAction {
    /// `"set_value"` | `"toggle"` | `"select_index"` | `"spin"` | `"scroll"` | `"click"` | `"hide"` | `"close"` | `"unload"`
    pub(crate) action: String,
    #[serde(default)]
    pub(crate) control: String,
    #[serde(default)]
    pub(crate) value: String,
    #[serde(default)]
    pub(crate) checked: Option<bool>,
    #[serde(default)]
    pub(crate) index: Option<i32>,
    #[serde(default)]
    pub(crate) delta: Option<i64>,
    #[serde(default)]
    pub(crate) close_mode: Option<i32>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct UserFormRunRequest {
    pub(crate) form_name: String,
    #[serde(default = "default_true")]
    pub(crate) modal: bool,
    #[serde(default)]
    pub(crate) cancel_query_close: bool,
    #[serde(default)]
    pub(crate) controls: Vec<UserFormControlSpec>,
    #[serde(default)]
    pub(crate) actions: Vec<UserFormEventAction>,
    #[serde(default)]
    pub(crate) snapshot: Option<WorkbookSnapshot>,
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct UserFormRunResponse {
    pub(crate) form_name: String,
    pub(crate) modal: bool,
    pub(crate) visible: bool,
    pub(crate) unloaded: bool,
    pub(crate) events: Vec<String>,
    pub(crate) controls: Vec<UserFormControlSpec>,
    pub(crate) mutations: Vec<HostMutation>,
}

/// Run a UserForm lifecycle against `snapshot`, returning final controls, exact ordered event log,
/// and any `ControlSource` cell mutations to commit atomically via `HOST_OP_APPLY_BATCH`.
pub(crate) fn run_userform(
    req: &UserFormRunRequest,
    fallback_snapshot: &WorkbookSnapshot,
) -> UserFormRunResponse {
    let snap = req.snapshot.as_ref().unwrap_or(fallback_snapshot);
    let mut controls: Vec<UserFormControlSpec> = req
        .controls
        .iter()
        .take(MAX_FORM_CONTROLS)
        .cloned()
        .collect();
    let mut events: Vec<String> = Vec::new();
    let mut mutations: Vec<HostMutation> = Vec::new();
    let mut visible = true;
    let mut unloaded = false;

    // 1. Pull initial values from `ControlSource` cells into bound controls before Initialize.
    for ctrl in &mut controls {
        if let Some(ref src) = ctrl.control_source
            && let Some((sheet_name, r, c)) = resolve_control_source(snap, src)
            && let Some(val) = read_snapshot_cell(snap, &sheet_name, r, c)
        {
            apply_cell_to_control(ctrl, &val);
        }
    }

    // 2. Exact MSForms lifecycle start: Initialize -> Activate.
    events.push(format!("{}_Initialize", req.form_name));
    events.push(format!("{}_Activate", req.form_name));

    // 3. Process scripted/UI control events and 2-way `ControlSource` write-back.
    for act in req.actions.iter().take(MAX_FORM_ACTIONS) {
        if unloaded {
            break;
        }
        match act.action.as_str() {
            "set_value" => {
                if let Some(ctrl) = controls.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&act.control)) {
                    ctrl.value = act.value.clone();
                    if let Ok(n) = act.value.trim().parse::<i64>() {
                        ctrl.numeric_value = n.clamp(ctrl.min, ctrl.max);
                    }
                    events.push(format!("{}_Change", ctrl.name));
                    sync_control_to_source(snap, ctrl, &mut mutations);
                }
            }
            "toggle" => {
                let target_idx = controls
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(&act.control));
                if let Some(idx) = target_idx {
                    let is_opt = controls[idx].kind.eq_ignore_ascii_case("OptionButton");
                    let group = controls[idx].group_name.clone();
                    let next_checked = act.checked.unwrap_or(!controls[idx].checked);
                    if is_opt && next_checked {
                        for (j, other) in controls.iter_mut().enumerate() {
                            if j != idx
                                && other.kind.eq_ignore_ascii_case("OptionButton")
                                && other.group_name == group
                            {
                                other.checked = false;
                            }
                        }
                    }
                    controls[idx].checked = next_checked;
                    controls[idx].value = if next_checked { "True".to_owned() } else { "False".to_owned() };
                    events.push(format!("{}_Click", controls[idx].name));
                    sync_control_to_source(snap, &controls[idx], &mut mutations);
                }
            }
            "select_index" => {
                if let Some(ctrl) = controls.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&act.control)) {
                    let idx = act.index.unwrap_or(0);
                    if idx >= 0 && (idx as usize) < ctrl.items.len() {
                        ctrl.selected_index = idx;
                        ctrl.value = ctrl.items[idx as usize].clone();
                        ctrl.numeric_value = idx as i64;
                    } else if ctrl.kind.eq_ignore_ascii_case("MultiPage")
                        || ctrl.kind.eq_ignore_ascii_case("TabStrip")
                    {
                        ctrl.selected_index = idx.max(0);
                        ctrl.numeric_value = idx.max(0) as i64;
                    }
                    events.push(format!("{}_Change", ctrl.name));
                    sync_control_to_source(snap, ctrl, &mut mutations);
                }
            }
            "spin" | "scroll" => {
                if let Some(ctrl) = controls.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&act.control)) {
                    let next = (ctrl.numeric_value + act.delta.unwrap_or(1)).clamp(ctrl.min, ctrl.max);
                    ctrl.numeric_value = next;
                    ctrl.value = next.to_string();
                    events.push(format!("{}_Change", ctrl.name));
                    sync_control_to_source(snap, ctrl, &mut mutations);
                }
            }
            "click" => {
                if let Some(ctrl) = controls.iter().find(|c| c.name.eq_ignore_ascii_case(&act.control)) {
                    events.push(format!("{}_Click", ctrl.name));
                }
            }
            "hide" => {
                visible = false;
                events.push(format!("{}_Hide", req.form_name));
            }
            "close" | "unload" => {
                let mode = act.close_mode.unwrap_or(if act.action == "unload" { 1 } else { 0 });
                events.push(format!("{}_QueryClose(CloseMode={mode})", req.form_name));
                if req.cancel_query_close && act.action == "close" {
                    // Cancel = True keeps form open without Terminate.
                    continue;
                }
                visible = false;
                unloaded = true;
                events.push(format!("{}_Terminate", req.form_name));
            }
            _ => {}
        }
    }

    UserFormRunResponse {
        form_name: req.form_name.clone(),
        modal: req.modal,
        visible,
        unloaded,
        events,
        controls,
        mutations,
    }
}

fn resolve_control_source(snap: &WorkbookSnapshot, spec: &str) -> Option<(String, u32, u32)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (sheet_name, cell_part) = match trimmed.rsplit_once('!') {
        Some((s, c)) => (ibis_calc::formula::unquote_sheet(s), c.trim()),
        None => {
            let active = snap
                .sheets
                .get(snap.active_sheet)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "Sheet1".to_owned());
            (active, trimmed)
        }
    };
    let parsed = parse_a1_range(cell_part)?;
    Some((sheet_name, parsed.r1, parsed.c1))
}

fn read_snapshot_cell(snap: &WorkbookSnapshot, sheet_name: &str, row: u32, col: u32) -> Option<CellValJson> {
    let sheet = snap
        .sheets
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(sheet_name))?;
    sheet
        .cells
        .iter()
        .find(|c| c.row == row && c.col == col)
        .map(|c| c.value.clone())
}

fn apply_cell_to_control(ctrl: &mut UserFormControlSpec, val: &CellValJson) {
    match val {
        CellValJson::Empty => {
            ctrl.value.clear();
            ctrl.checked = false;
        }
        CellValJson::Text(s) => {
            ctrl.value = s.clone();
            if let Some(pos) = ctrl.items.iter().position(|it| it == s) {
                ctrl.selected_index = pos as i32;
            }
        }
        CellValJson::Number(n) => {
            ctrl.value = if n.fract() == 0.0 {
                format!("{}", *n as i64)
            } else {
                n.to_string()
            };
            ctrl.numeric_value = (*n as i64).clamp(ctrl.min, ctrl.max);
            ctrl.checked = *n != 0.0;
        }
        CellValJson::Bool(b) => {
            ctrl.checked = *b;
            ctrl.value = if *b { "True".to_owned() } else { "False".to_owned() };
        }
        CellValJson::Error(e) => {
            ctrl.value = e.clone();
        }
    }
}

fn sync_control_to_source(
    snap: &WorkbookSnapshot,
    ctrl: &UserFormControlSpec,
    mutations: &mut Vec<HostMutation>,
) {
    let Some(ref src) = ctrl.control_source else {
        return;
    };
    let Some((sheet, row, col)) = resolve_control_source(snap, src) else {
        return;
    };
    let value = if ctrl.kind.eq_ignore_ascii_case("CheckBox")
        || ctrl.kind.eq_ignore_ascii_case("OptionButton")
    {
        CellValJson::Bool(ctrl.checked)
    } else if ctrl.kind.eq_ignore_ascii_case("SpinButton")
        || ctrl.kind.eq_ignore_ascii_case("ScrollBar")
    {
        CellValJson::Number(ctrl.numeric_value as f64)
    } else if let Ok(n) = ctrl.value.trim().parse::<f64>()
        && !ctrl.value.trim().is_empty()
    {
        CellValJson::Number(n)
    } else {
        CellValJson::Text(ctrl.value.clone())
    };
    mutations.push(HostMutation::SetCellValue {
        sheet,
        row,
        col,
        value,
    });
}
