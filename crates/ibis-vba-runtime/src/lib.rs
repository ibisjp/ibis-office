// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! On-demand dynamic library (`ibis_vba.dll` / `libibis_vba.dylib` / `libibis_vba.so`)
//! hosting the VBA runtime, MS-OVBA reader, Excel object model, and security sandbox outside
//! `ibisOffice.exe` (GitHub issue #252).
//!
//! Every exported `extern "C"` entrypoint is wrapped in [`std::panic::catch_unwind`] so a Rust
//! panic never unwinds across the FFI boundary (enforced by rule test `RT2`).

mod array_list;
mod cell_text;
mod excel_calc;
mod excel_host;
mod local_terms;
mod msxml;
mod native_declare;
mod ovba_project;
mod protocol;
mod sandbox;
mod sqlite_schema;
mod text_open;
mod userform;
mod vbe_debugger;
mod vbe_tools;

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use ibis_vba_abi::{
    HOST_OP_APPLY_BATCH, HOST_OP_GET_WORKBOOK_SNAPSHOT, IBIS_VBA_ABI_VERSION,
    IBIS_VBA_ERR_HOST, IBIS_VBA_ERR_INVALID_ARG, IBIS_VBA_ERR_PANIC, IBIS_VBA_ERR_PARSE,
    IBIS_VBA_ERR_RUNTIME, IBIS_VBA_ERR_SESSION, IBIS_VBA_ERR_UNSUPPORTED_OP, IBIS_VBA_ERR_UTF8,
    IBIS_VBA_OK, IbisVbaBuf, IbisVbaHostVtable, IbisVbaSession, OP_EVAL_EXPR, OP_INVOKE_PROC,
    OP_LOAD_MODULE, OP_LOAD_MODULES, OP_LOAD_VBA_PROJECT, OP_PING, OP_RESET_SESSION,
    OP_RUN_WORKBOOK_MACRO, OP_SET_SANDBOX_CONFIG, OP_TEST_ECHO_LARGE, OP_TEST_PANIC,
    OP_VBE_COMPLETE, OP_VBE_DEBUG_EVAL, OP_VBE_DEBUG_START, OP_VBE_DEBUG_STEP,
    OP_VBE_DIAGNOSTICS, OP_VBE_LIST_MODULES, OP_VBE_RECORD_ACTIONS, OP_VBE_USERFORM_RUN,
    OP_VBE_WRITE_PROJECT_BIN, decode_fields, encode_fields,
};

use crate::excel_host::ExcelHost;
use crate::ovba_project::{ParsedProjectModule, compile_modules, read_vba_project};
use crate::protocol::{
    LoadModulesRequest, ModuleSpec, ProjectSummary, RunMacroRequest, RunMacroResult, SandboxConfig,
    WorkbookSnapshot,
};
use crate::userform::{UserFormRunRequest, run_userform};
use crate::vbe_debugger::{
    ActiveDebugSession, DebugEvalRequest, DebugStartRequest, DebugStepRequest,
};
use crate::vbe_tools::{
    CompletionRequest, RecordMacroRequest, check_diagnostics, compute_completions,
    generate_recorded_macro, write_vba_project_bin,
};

/// Upper cap for `OP_TEST_ECHO_LARGE` allocations (16 MiB).
const MAX_ECHO_LARGE_BYTES: usize = 16 * 1024 * 1024;

struct RuntimeSession {
    host: IbisVbaHostVtable,
    loaded: Option<ibis_vba::Session>,
    project_modules: Vec<ParsedProjectModule>,
    project_summary: ProjectSummary,
    sandbox: SandboxConfig,
    active_debug: Option<ActiveDebugSession>,
}

fn vec_into_buf(mut bytes: Vec<u8>) -> IbisVbaBuf {
    if bytes.capacity() == 0 {
        return IbisVbaBuf::empty();
    }
    let ptr = bytes.as_mut_ptr();
    let len = bytes.len();
    let cap = bytes.capacity();
    std::mem::forget(bytes);
    IbisVbaBuf { ptr, len, cap }
}

unsafe fn write_resp(resp_out: *mut IbisVbaBuf, bytes: Vec<u8>) {
    if !resp_out.is_null() {
        unsafe {
            *resp_out = vec_into_buf(bytes);
        }
    }
}

fn run_workbook_macro(session: &mut RuntimeSession, req_bytes: &[u8]) -> (i32, Vec<u8>) {
    let req: RunMacroRequest = match serde_json::from_slice(req_bytes) {
        Ok(r) => r,
        Err(e) => {
            return (
                IBIS_VBA_ERR_INVALID_ARG,
                format!("invalid RunMacroRequest JSON: {e}").into_bytes(),
            );
        }
    };

    let snapshot: WorkbookSnapshot = match req.snapshot {
        Some(s) => s,
        None => match session.host.invoke(HOST_OP_GET_WORKBOOK_SNAPSHOT, &[]) {
            Some((IBIS_VBA_OK, bytes)) => match serde_json::from_slice(&bytes) {
                Ok(s) => s,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_HOST,
                        format!("invalid WorkbookSnapshot from host: {e}").into_bytes(),
                    );
                }
            },
            Some((code, bytes)) => {
                return (
                    code,
                    format!(
                        "host snapshot callback failed: {}",
                        String::from_utf8_lossy(&bytes)
                    )
                    .into_bytes(),
                );
            }
            None => WorkbookSnapshot::default(),
        },
    };

    let sandbox_cfg = req.sandbox.unwrap_or_else(|| session.sandbox.clone());
    let mut excel_host = ExcelHost::new(snapshot, sandbox_cfg, session.host);

    let classes: Vec<(&str, ibis_vba::Module)> = session
        .project_modules
        .iter()
        .filter(|m| m.kind.eq_ignore_ascii_case("class"))
        .map(|m| (m.name.as_str(), m.compiled.clone()))
        .collect();

    let mut result = RunMacroResult::default();

    if req.mode.eq_ignore_ascii_case("auto_open") {
        if session.project_summary.auto_open_ambiguous {
            return (
                IBIS_VBA_ERR_RUNTIME,
                encode_fields(&["450", "Ambiguous Auto_Open procedure across multiple modules"]),
            );
        }
        // 1. Run `ThisWorkbook.Workbook_Open` if present.
        if session.project_summary.has_workbook_open
            && let Some(wb_mod) = session.project_modules.iter().find(|m| {
                m.kind.eq_ignore_ascii_case("workbook") || m.name.eq_ignore_ascii_case("thisworkbook")
            }) {
                match invoke_module_proc(wb_mod, "Workbook_Open", &session.project_modules, &classes, &mut excel_host) {
                    Ok(eval) => {
                        result.auto_macros_run.push("Workbook_Open".to_owned());
                        result.immediate_output.extend(eval.immediate_output);
                    }
                    Err(err) => {
                        return (
                            IBIS_VBA_ERR_RUNTIME,
                            encode_fields(&[&err.number.to_string(), &err.message]),
                        );
                    }
                }
            }
        // 2. Run standard module `Auto_Open` if present.
        if let Some(ref mod_name) = session.project_summary.auto_open_module
            && let Some(std_mod) = session
                .project_modules
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(mod_name))
            {
                match invoke_module_proc(std_mod, "Auto_Open", &session.project_modules, &classes, &mut excel_host) {
                    Ok(eval) => {
                        result.auto_macros_run.push(format!("{}.Auto_Open", std_mod.name));
                        result.immediate_output.extend(eval.immediate_output);
                    }
                    Err(err) => {
                        return (
                            IBIS_VBA_ERR_RUNTIME,
                            encode_fields(&[&err.number.to_string(), &err.message]),
                        );
                    }
                }
            }
    } else {
        // Explicit procedure invocation (`"Module.Proc"` or `"Proc"`).
        let (target_mod_name, proc_name) = match req.proc_name.split_once('.') {
            Some((m, p)) => (Some(m.trim()), p.trim()),
            None => (None, req.proc_name.trim()),
        };
        if proc_name.is_empty() {
            return (IBIS_VBA_ERR_INVALID_ARG, b"missing procedure name".to_vec());
        }
        let target_mod = if let Some(mname) = target_mod_name {
            session
                .project_modules
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(mname))
        } else {
            // Prefer a module whose source defines `Sub/Function <proc_name>`, else first non-class module.
            session
                .project_modules
                .iter()
                .find(|m| !m.kind.eq_ignore_ascii_case("class") && module_mentions_proc(&m.source, proc_name))
                .or_else(|| {
                    session
                        .project_modules
                        .iter()
                        .find(|m| !m.kind.eq_ignore_ascii_case("class"))
                })
        };

        let Some(target_mod) = target_mod else {
            return (
                IBIS_VBA_ERR_SESSION,
                b"no VBA module loaded in session".to_vec(),
            );
        };

        match invoke_module_proc(target_mod, proc_name, &session.project_modules, &classes, &mut excel_host) {
            Ok(eval) => {
                result.value_text = eval.value.text();
                result.immediate_output = eval.immediate_output;
            }
            Err(err) => {
                return (
                    IBIS_VBA_ERR_RUNTIME,
                    encode_fields(&[&err.number.to_string(), &err.message]),
                );
            }
        }
    }

    // Commit mutations atomically to host via `HOST_OP_APPLY_BATCH` (exact 1-step Undo!).
    if !excel_host.mutations.is_empty() && session.host.host_call.is_some() {
        let batch_json = match serde_json::to_vec(&excel_host.mutations) {
            Ok(b) => b,
            Err(e) => {
                return (
                    IBIS_VBA_ERR_HOST,
                    format!("failed to serialize host mutations: {e}").into_bytes(),
                );
            }
        };
        if let Some((status, resp_bytes)) = session.host.invoke(HOST_OP_APPLY_BATCH, &batch_json)
            && status != IBIS_VBA_OK {
                return (
                    IBIS_VBA_ERR_HOST,
                    format!(
                        "host failed to apply mutation batch: {}",
                        String::from_utf8_lossy(&resp_bytes)
                    )
                    .into_bytes(),
                );
            }
    }

    result.mutations = excel_host.mutations;
    result.external_adodb_blocked = excel_host.sandbox_objects.external_adodb_blocked;
    if req.return_snapshot {
        result.final_snapshot = Some(excel_host.workbooks.swap_remove(0));
    }

    match serde_json::to_vec(&result) {
        Ok(bytes) => (IBIS_VBA_OK, bytes),
        Err(e) => (
            IBIS_VBA_ERR_HOST,
            format!("failed to serialize RunMacroResult: {e}").into_bytes(),
        ),
    }
}

fn invoke_module_proc(
    target: &ParsedProjectModule,
    proc_name: &str,
    all_modules: &[ParsedProjectModule],
    classes: &[(&str, ibis_vba::Module)],
    host: &mut ExcelHost,
) -> Result<ibis_vba::Evaluation, ibis_vba::RuntimeError> {
    let mut main_session = if classes.is_empty() {
        target.compiled.load()?
    } else {
        target.compiled.load_with_classes(classes)?
    };

    let mut peers: BTreeMap<String, ibis_vba::Session> = BTreeMap::new();
    for other in all_modules {
        if other.name.eq_ignore_ascii_case(&target.name) || other.kind.eq_ignore_ascii_case("class") {
            continue;
        }
        let s = if classes.is_empty() {
            other.compiled.load()?
        } else {
            other.compiled.load_with_classes(classes)?
        };
        peers.insert(other.name.to_lowercase(), s);
    }

    if peers.is_empty() {
        main_session.invoke_with_host(proc_name, &[], host)
    } else {
        main_session.invoke_with_project(proc_name, &[], &mut peers, host)
    }
}

fn module_mentions_proc(source: &str, proc_name: &str) -> bool {
    let target = proc_name.to_ascii_lowercase();
    for line in source.lines() {
        let lower = line.trim().to_ascii_lowercase();
        for prefix in [
            "sub ",
            "public sub ",
            "private sub ",
            "function ",
            "public function ",
            "private function ",
        ] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                let name = rest
                    .trim_start()
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or("");
                if name == target {
                    return true;
                }
            }
        }
    }
    false
}

fn fetch_host_snapshot(host: &IbisVbaHostVtable) -> Option<WorkbookSnapshot> {
    match host.invoke(HOST_OP_GET_WORKBOOK_SNAPSHOT, &[]) {
        Some((IBIS_VBA_OK, bytes)) => serde_json::from_slice(&bytes).ok(),
        _ => None,
    }
}

fn commit_host_mutations(
    host: &IbisVbaHostVtable,
    mutations: &[crate::protocol::HostMutation],
) -> Result<(), (i32, Vec<u8>)> {
    if mutations.is_empty() || host.host_call.is_none() {
        return Ok(());
    }
    let batch_json = serde_json::to_vec(mutations).map_err(|e| {
        (
            IBIS_VBA_ERR_HOST,
            format!("failed to serialize host mutations: {e}").into_bytes(),
        )
    })?;
    if let Some((code, msg)) = host.invoke(HOST_OP_APPLY_BATCH, &batch_json)
        && code != IBIS_VBA_OK
    {
        return Err((code, msg));
    }
    Ok(())
}

fn dispatch(session: &mut RuntimeSession, op: u32, req: &[u8]) -> (i32, Vec<u8>) {
    match op {
        OP_PING => (IBIS_VBA_OK, req.to_vec()),
        OP_RESET_SESSION => {
            session.loaded = None;
            session.project_modules.clear();
            session.project_summary = ProjectSummary::default();
            session.active_debug = None;
            (IBIS_VBA_OK, Vec::new())
        }
        OP_LOAD_MODULE => {
            let Ok(source) = std::str::from_utf8(req) else {
                return (IBIS_VBA_ERR_UTF8, b"VBA source is not valid UTF-8".to_vec());
            };
            let module = match ibis_vba::parse_module(source) {
                Ok(m) => m,
                Err(err) => return (IBIS_VBA_ERR_PARSE, err.to_string().into_bytes()),
            };
            match module.load() {
                Ok(loaded) => {
                    session.loaded = Some(loaded);
                    // Also mirror into project_modules so `OP_RUN_WORKBOOK_MACRO` works seamlessly.
                    let spec = crate::protocol::ModuleSpec {
                        name: "Module1".to_owned(),
                        kind: "standard".to_owned(),
                        source: source.to_owned(),
                    };
                    if let Ok((mods, summary)) = compile_modules(&[spec]) {
                        session.project_modules = mods;
                        session.project_summary = summary;
                    }
                    (IBIS_VBA_OK, Vec::new())
                }
                Err(err) => (
                    IBIS_VBA_ERR_RUNTIME,
                    encode_fields(&[&err.number.to_string(), &err.message]),
                ),
            }
        }
        OP_LOAD_VBA_PROJECT => {
            let specs = match read_vba_project(req) {
                Ok(s) => s,
                Err(e) => return (IBIS_VBA_ERR_PARSE, e.into_bytes()),
            };
            match compile_modules(&specs) {
                Ok((mods, summary)) => {
                    let resp = serde_json::to_vec(&summary).unwrap_or_default();
                    session.project_modules = mods;
                    session.project_summary = summary;
                    (IBIS_VBA_OK, resp)
                }
                Err(e) => (IBIS_VBA_ERR_PARSE, e.into_bytes()),
            }
        }
        OP_LOAD_MODULES => {
            let parsed_req: LoadModulesRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid LoadModulesRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            match compile_modules(&parsed_req.modules) {
                Ok((mods, summary)) => {
                    let resp = serde_json::to_vec(&summary).unwrap_or_default();
                    session.project_modules = mods;
                    session.project_summary = summary;
                    (IBIS_VBA_OK, resp)
                }
                Err(e) => (IBIS_VBA_ERR_PARSE, e.into_bytes()),
            }
        }
        OP_SET_SANDBOX_CONFIG => match serde_json::from_slice::<SandboxConfig>(req) {
            Ok(cfg) => {
                session.sandbox = cfg;
                (IBIS_VBA_OK, Vec::new())
            }
            Err(e) => (
                IBIS_VBA_ERR_INVALID_ARG,
                format!("invalid SandboxConfig JSON: {e}").into_bytes(),
            ),
        },
        OP_RUN_WORKBOOK_MACRO => run_workbook_macro(session, req),
        OP_VBE_DIAGNOSTICS => {
            let parsed_req: LoadModulesRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid LoadModulesRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let diag = check_diagnostics(&parsed_req);
            (IBIS_VBA_OK, serde_json::to_vec(&diag).unwrap_or_default())
        }
        OP_VBE_COMPLETE => {
            let parsed_req: CompletionRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid CompletionRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let resp = compute_completions(&parsed_req, &session.project_modules, &session.sandbox);
            (IBIS_VBA_OK, serde_json::to_vec(&resp).unwrap_or_default())
        }
        OP_VBE_DEBUG_START => {
            session.active_debug = None;
            let parsed_req: DebugStartRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid DebugStartRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let snapshot = match parsed_req.snapshot {
                Some(s) => s,
                None => fetch_host_snapshot(&session.host).unwrap_or_default(),
            };
            let sandbox = parsed_req.sandbox.unwrap_or_else(|| session.sandbox.clone());
            match ActiveDebugSession::start(
                session.project_modules.clone(),
                parsed_req.proc_name,
                parsed_req.breakpoints,
                parsed_req.start_paused,
                snapshot,
                sandbox,
            ) {
                Ok((dbg, state, mutations)) => {
                    if let Some(batch) = mutations
                        && let Err((code, msg)) = commit_host_mutations(&session.host, &batch)
                    {
                        return (code, msg);
                    }
                    if state.status == "paused" {
                        session.active_debug = Some(dbg);
                    }
                    (IBIS_VBA_OK, serde_json::to_vec(&state).unwrap_or_default())
                }
                Err(e) => (IBIS_VBA_ERR_SESSION, e.into_bytes()),
            }
        }
        OP_VBE_DEBUG_STEP => {
            let parsed_req: DebugStepRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid DebugStepRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let Some(dbg) = session.active_debug.as_mut() else {
                return (
                    IBIS_VBA_ERR_SESSION,
                    b"no active VBA debug session".to_vec(),
                );
            };
            let (state, mutations) = dbg.step(&parsed_req.action);
            if state.status != "paused" {
                session.active_debug = None;
            }
            if let Some(batch) = mutations
                && let Err((code, msg)) = commit_host_mutations(&session.host, &batch)
            {
                return (code, msg);
            }
            (IBIS_VBA_OK, serde_json::to_vec(&state).unwrap_or_default())
        }
        OP_VBE_DEBUG_EVAL => {
            let parsed_req: DebugEvalRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid DebugEvalRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let Some(dbg) = session.active_debug.as_mut() else {
                return (
                    IBIS_VBA_ERR_SESSION,
                    b"no active VBA debug session".to_vec(),
                );
            };
            let resp = dbg.eval(parsed_req.expr);
            (IBIS_VBA_OK, serde_json::to_vec(&resp).unwrap_or_default())
        }
        OP_VBE_WRITE_PROJECT_BIN => {
            let specs: Vec<ModuleSpec> = if req.is_empty() {
                session
                    .project_modules
                    .iter()
                    .map(|m| ModuleSpec {
                        name: m.name.clone(),
                        kind: m.kind.clone(),
                        source: m.source.clone(),
                    })
                    .collect()
            } else {
                match serde_json::from_slice::<LoadModulesRequest>(req) {
                    Ok(r) => r.modules,
                    Err(e) => {
                        return (
                            IBIS_VBA_ERR_INVALID_ARG,
                            format!("invalid LoadModulesRequest JSON: {e}").into_bytes(),
                        );
                    }
                }
            };
            match write_vba_project_bin(&specs) {
                Ok(bytes) => (IBIS_VBA_OK, bytes),
                Err(e) => (IBIS_VBA_ERR_HOST, e.into_bytes()),
            }
        }
        OP_VBE_RECORD_ACTIONS => {
            let parsed_req: RecordMacroRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid RecordMacroRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let resp = generate_recorded_macro(&parsed_req);
            (IBIS_VBA_OK, serde_json::to_vec(&resp).unwrap_or_default())
        }
        OP_VBE_USERFORM_RUN => {
            let parsed_req: UserFormRunRequest = match serde_json::from_slice(req) {
                Ok(r) => r,
                Err(e) => {
                    return (
                        IBIS_VBA_ERR_INVALID_ARG,
                        format!("invalid UserFormRunRequest JSON: {e}").into_bytes(),
                    );
                }
            };
            let fallback = if parsed_req.snapshot.is_none() {
                fetch_host_snapshot(&session.host).unwrap_or_default()
            } else {
                WorkbookSnapshot::default()
            };
            let resp = run_userform(&parsed_req, &fallback);
            if !resp.mutations.is_empty()
                && let Err((code, msg)) = commit_host_mutations(&session.host, &resp.mutations)
            {
                return (code, msg);
            }
            (IBIS_VBA_OK, serde_json::to_vec(&resp).unwrap_or_default())
        }
        OP_VBE_LIST_MODULES => {
            let specs: Vec<ModuleSpec> = session
                .project_modules
                .iter()
                .map(|m| ModuleSpec {
                    name: m.name.clone(),
                    kind: m.kind.clone(),
                    source: m.source.clone(),
                })
                .collect();
            let resp = serde_json::json!({
                "modules": specs,
                "summary": &session.project_summary,
            });
            (IBIS_VBA_OK, serde_json::to_vec(&resp).unwrap_or_default())
        }
        OP_INVOKE_PROC => {
            let Some(fields) = decode_fields(req) else {
                return (
                    IBIS_VBA_ERR_INVALID_ARG,
                    b"invalid invoke request framing".to_vec(),
                );
            };
            let Some(proc_name) = fields.first() else {
                return (IBIS_VBA_ERR_INVALID_ARG, b"missing procedure name".to_vec());
            };
            let Some(loaded) = session.loaded.as_mut() else {
                return (
                    IBIS_VBA_ERR_SESSION,
                    b"no VBA module loaded in session".to_vec(),
                );
            };
            match loaded.invoke(proc_name, &[]) {
                Ok(eval) => {
                    let value_text = eval.value.text();
                    let mut out: Vec<&str> = Vec::with_capacity(1 + eval.immediate_output.len());
                    out.push(&value_text);
                    for line in &eval.immediate_output {
                        out.push(line.as_str());
                    }
                    (IBIS_VBA_OK, encode_fields(&out))
                }
                Err(err) => (
                    IBIS_VBA_ERR_RUNTIME,
                    encode_fields(&[&err.number.to_string(), &err.message]),
                ),
            }
        }
        OP_EVAL_EXPR => {
            let Ok(expr) = std::str::from_utf8(req) else {
                return (
                    IBIS_VBA_ERR_UTF8,
                    b"VBA expression is not valid UTF-8".to_vec(),
                );
            };
            let wrapper =
                format!("Function __ibis_eval()\n    __ibis_eval = ({expr})\nEnd Function\n");
            let module = match ibis_vba::parse_module(&wrapper) {
                Ok(m) => m,
                Err(err) => return (IBIS_VBA_ERR_PARSE, err.to_string().into_bytes()),
            };
            let mut tmp = match module.load() {
                Ok(s) => s,
                Err(err) => {
                    return (
                        IBIS_VBA_ERR_RUNTIME,
                        encode_fields(&[&err.number.to_string(), &err.message]),
                    );
                }
            };
            match tmp.invoke("__ibis_eval", &[]) {
                Ok(eval) => (IBIS_VBA_OK, eval.value.text().into_bytes()),
                Err(err) => (
                    IBIS_VBA_ERR_RUNTIME,
                    encode_fields(&[&err.number.to_string(), &err.message]),
                ),
            }
        }
        OP_TEST_PANIC => {
            panic!("ibis-vba-runtime intentional test panic (T05)");
        }
        OP_TEST_ECHO_LARGE => {
            if req.len() != 4 {
                return (
                    IBIS_VBA_ERR_INVALID_ARG,
                    b"OP_TEST_ECHO_LARGE requires 4-byte LE length".to_vec(),
                );
            }
            let size = u32::from_le_bytes([req[0], req[1], req[2], req[3]]) as usize;
            if size > MAX_ECHO_LARGE_BYTES {
                return (
                    IBIS_VBA_ERR_INVALID_ARG,
                    b"OP_TEST_ECHO_LARGE exceeds 16 MiB cap".to_vec(),
                );
            }
            let mut buf = Vec::with_capacity(size);
            for i in 0..size {
                buf.push((i % 251) as u8);
            }
            (IBIS_VBA_OK, buf)
        }
        _ => (IBIS_VBA_ERR_UNSUPPORTED_OP, b"unsupported VBA op".to_vec()),
    }
}

/// Return the ABI version compiled into this dynamic library.
#[unsafe(no_mangle)]
pub extern "C" fn ibis_vba_abi_version() -> u32 {
    catch_unwind(|| IBIS_VBA_ABI_VERSION).unwrap_or(0)
}

/// Allocate a new VBA runtime session owned by the dynamic library.
///
/// # Safety
/// If `host` is non-null, it must point to a valid, readable [`IbisVbaHostVtable`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ibis_vba_session_new(
    host: *const IbisVbaHostVtable,
) -> *mut IbisVbaSession {
    catch_unwind(AssertUnwindSafe(|| {
        let host_table = if host.is_null() {
            IbisVbaHostVtable::none()
        } else {
            // SAFETY: caller guarantees `host` is a valid readable pointer when non-null.
            unsafe { *host }
        };
        let session = Box::new(RuntimeSession {
            host: host_table,
            loaded: None,
            project_modules: Vec::new(),
            project_summary: ProjectSummary::default(),
            sandbox: SandboxConfig::default(),
            active_debug: None,
        });
        Box::into_raw(session) as *mut IbisVbaSession
    }))
    .unwrap_or(std::ptr::null_mut())
}

/// Free a session allocated by [`ibis_vba_session_new`]. Null pointers are ignored.
///
/// # Safety
/// If `session` is non-null, it must have been returned by [`ibis_vba_session_new`] and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ibis_vba_session_free(session: *mut IbisVbaSession) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !session.is_null() {
            // SAFETY: `session` was produced by `ibis_vba_session_new` and not yet freed.
            unsafe {
                drop(Box::from_raw(session as *mut RuntimeSession));
            }
        }
    }));
}

/// Invoke an operation on a session, writing any DLL-owned response bytes into `resp_out`.
///
/// # Safety
/// - `session` must be null or a live handle returned by [`ibis_vba_session_new`].
/// - If `req_len > 0`, `req_ptr` must point to `req_len` readable bytes.
/// - If `resp_out` is non-null, it must point to a valid writable [`IbisVbaBuf`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ibis_vba_invoke(
    session: *mut IbisVbaSession,
    op: u32,
    req_ptr: *const u8,
    req_len: usize,
    resp_out: *mut IbisVbaBuf,
) -> i32 {
    if !resp_out.is_null() {
        // SAFETY: caller passes a valid writable `resp_out` pointer when non-null.
        unsafe {
            *resp_out = IbisVbaBuf::empty();
        }
    }
    let result = catch_unwind(AssertUnwindSafe(|| {
        if session.is_null() {
            return (IBIS_VBA_ERR_INVALID_ARG, b"null session pointer".to_vec());
        }
        if req_ptr.is_null() && req_len > 0 {
            return (
                IBIS_VBA_ERR_INVALID_ARG,
                b"null request pointer with non-zero length".to_vec(),
            );
        }
        let req = if req_ptr.is_null() || req_len == 0 {
            &[]
        } else {
            // SAFETY: caller guarantees `req_ptr` points to `req_len` readable bytes.
            unsafe { std::slice::from_raw_parts(req_ptr, req_len) }
        };
        // SAFETY: `session` is a live `RuntimeSession` from `ibis_vba_session_new`, single-threaded per session.
        let session_ref = unsafe { &mut *(session as *mut RuntimeSession) };
        dispatch(session_ref, op, req)
    }));
    match result {
        Ok((status, bytes)) => {
            // SAFETY: `resp_out` is checked for null inside `write_resp`.
            unsafe { write_resp(resp_out, bytes) };
            status
        }
        Err(_) => {
            // SAFETY: `resp_out` is checked for null inside `write_resp`.
            unsafe {
                write_resp(
                    resp_out,
                    b"panic caught across ibis_vba FFI boundary".to_vec(),
                )
            };
            IBIS_VBA_ERR_PANIC
        }
    }
}

/// Free a buffer returned by [`ibis_vba_invoke`]. Null or zero-capacity buffers are ignored.
///
/// # Safety
/// `buf` must either be empty (`ptr.is_null()` or `cap == 0`) or have been allocated by
/// [`ibis_vba_invoke`] in this same dynamic library and not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ibis_vba_free_buf(buf: IbisVbaBuf) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !buf.ptr.is_null() && buf.cap > 0 {
            // SAFETY: `buf` came from `vec_into_buf` in this same DLL and has not been freed yet.
            unsafe {
                drop(Vec::from_raw_parts(buf.ptr, buf.len, buf.cap));
            }
        }
    }));
}
