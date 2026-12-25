// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc. and Yuusuke9228 (contributed under the ibisOffice CLA, https://github.com/ibisjp/ibis-office/issues/252#issuecomment-7037009926)
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! Live VBA debugger session inside `ibis_vba.dll` (GitHub issue #252 T28 / R16).
//!
//! Runs the real [`ibis_vba::Debugger`] loop on a dedicated thread synchronized with the caller
//! via bounded request/response `mpsc` channels. While paused inside `Debugger::stopped`, the
//! debugger inspects locals, call stack, and evaluates watch/Immediate expressions strictly through
//! `DebugStop::evaluate_expression` (side-effect-free inspection; mutating calls/getters are
//! rejected cleanly). Stopping mid-run aborts cleanly without committing any host batch mutations.

use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

use ibis_vba::{DebugAction, DebugLocation, DebugStop, Debugger, Session};
use ibis_vba_abi::IbisVbaHostVtable;
use serde::{Deserialize, Serialize};

use crate::excel_host::ExcelHost;
use crate::ovba_project::{ParsedProjectModule, compile_modules};
use crate::protocol::{HostMutation, ModuleSpec, SandboxConfig, WorkbookSnapshot};

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DebugStartRequest {
    pub(crate) proc_name: String,
    #[serde(default)]
    pub(crate) breakpoints: Vec<DebugBreakpointSpec>,
    #[serde(default)]
    pub(crate) start_paused: bool,
    #[serde(default)]
    pub(crate) snapshot: Option<WorkbookSnapshot>,
    #[serde(default)]
    pub(crate) sandbox: Option<SandboxConfig>,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DebugBreakpointSpec {
    pub(crate) module: String,
    pub(crate) line: usize,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DebugStepRequest {
    /// `"step_in"` | `"step_over"` | `"step_out"` | `"continue"` | `"stop"`
    pub(crate) action: String,
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct DebugEvalRequest {
    pub(crate) expr: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DebugLocalItem {
    pub(crate) name: String,
    pub(crate) value: String,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DebugFrameItem {
    pub(crate) module: String,
    pub(crate) procedure: String,
    pub(crate) line: Option<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DebugStateResponse {
    /// `"paused"` | `"finished"` | `"stopped"` | `"error"`
    pub(crate) status: String,
    pub(crate) module: Option<String>,
    pub(crate) procedure: Option<String>,
    pub(crate) line: Option<usize>,
    pub(crate) locals: Vec<DebugLocalItem>,
    pub(crate) call_stack: Vec<DebugFrameItem>,
    pub(crate) immediate_output: Vec<String>,
    pub(crate) error: Option<String>,
    pub(crate) mutations_committed: usize,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct DebugEvalResponse {
    pub(crate) ok: bool,
    pub(crate) value: Option<String>,
    pub(crate) error: Option<String>,
}

enum WorkerCmd {
    Action(DebugAction),
    Eval(String),
}

enum WorkerEvent {
    Paused {
        module: String,
        procedure: String,
        line: usize,
        locals: Vec<DebugLocalItem>,
        call_stack: Vec<DebugFrameItem>,
    },
    EvalResult(DebugEvalResponse),
    Finished {
        stopped_by_user: bool,
        immediate_output: Vec<String>,
        mutations: Vec<HostMutation>,
        error: Option<String>,
    },
}

pub(crate) struct ActiveDebugSession {
    cmd_tx: Sender<WorkerCmd>,
    event_rx: Receiver<WorkerEvent>,
    worker: Option<JoinHandle<()>>,
    finished: bool,
}

impl Drop for ActiveDebugSession {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WorkerCmd::Action(DebugAction::Stop));
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

pub(crate) struct ChannelDebugger {
    breakpoints: HashSet<(String, usize)>,
    module_sources: BTreeMap<String, String>,
    default_module: String,
    start_paused: bool,
    stopped_by_user: bool,
    cmd_rx: Receiver<WorkerCmd>,
    event_tx: Sender<WorkerEvent>,
}

impl ChannelDebugger {
    fn line_for_location(&self, loc: DebugLocation<'_>) -> (String, usize) {
        let mod_name = loc
            .module
            .unwrap_or(&self.default_module)
            .to_owned();
        let line = self
            .module_sources
            .get(&mod_name.to_ascii_lowercase())
            .map_or(1, |src| byte_offset_to_line(src, loc.range.start));
        (mod_name, line)
    }
}

impl Debugger for ChannelDebugger {
    fn start_paused(&self) -> bool {
        self.start_paused
    }

    fn stop_requested(&self) -> bool {
        self.stopped_by_user
    }

    fn has_breakpoint(&self, location: DebugLocation<'_>) -> bool {
        let (mod_name, line) = self.line_for_location(location);
        self.breakpoints.contains(&(mod_name.to_ascii_lowercase(), line))
            || self.breakpoints.contains(&(String::new(), line))
    }

    fn stopped(&mut self, stop: DebugStop<'_>) -> DebugAction {
        let (mod_name, line) = self.line_for_location(stop.location);
        let locals: Vec<DebugLocalItem> = stop
            .locals
            .iter()
            .map(|l| DebugLocalItem {
                name: l.name.clone(),
                value: l.value.clone(),
            })
            .collect();
        let call_stack: Vec<DebugFrameItem> = stop
            .call_stack
            .iter()
            .map(|f| {
                let m = f.module.clone().unwrap_or_else(|| self.default_module.clone());
                let call_line = f.call_site.and_then(|r| {
                    self.module_sources
                        .get(&m.to_ascii_lowercase())
                        .map(|s| byte_offset_to_line(s, r.start))
                });
                DebugFrameItem {
                    module: m,
                    procedure: f.procedure.clone(),
                    line: call_line,
                }
            })
            .collect();

        if self
            .event_tx
            .send(WorkerEvent::Paused {
                module: mod_name,
                procedure: stop.location.procedure.to_owned(),
                line,
                locals,
                call_stack,
            })
            .is_err()
        {
            self.stopped_by_user = true;
            return DebugAction::Stop;
        }

        while let Ok(cmd) = self.cmd_rx.recv() {
            match cmd {
                WorkerCmd::Eval(expr) => {
                    let resp = match stop.evaluate_expression(&expr) {
                        Ok(val) => DebugEvalResponse {
                            ok: true,
                            value: Some(val),
                            error: None,
                        },
                        Err(err) => DebugEvalResponse {
                            ok: false,
                            value: None,
                            error: Some(err),
                        },
                    };
                    if self.event_tx.send(WorkerEvent::EvalResult(resp)).is_err() {
                        self.stopped_by_user = true;
                        return DebugAction::Stop;
                    }
                }
                WorkerCmd::Action(action) => {
                    if matches!(action, DebugAction::Stop) {
                        self.stopped_by_user = true;
                    }
                    return action;
                }
            }
        }
        self.stopped_by_user = true;
        DebugAction::Stop
    }
}

fn byte_offset_to_line(source: &str, offset: usize) -> usize {
    let clamped = offset.min(source.len());
    let mut line = 1usize;
    for &b in &source.as_bytes()[..clamped] {
        if b == b'\n' {
            line += 1;
        }
    }
    line
}

impl ActiveDebugSession {
    pub(crate) fn start(
        modules: Vec<ParsedProjectModule>,
        proc_name: String,
        breakpoints: Vec<DebugBreakpointSpec>,
        start_paused: bool,
        snapshot: WorkbookSnapshot,
        sandbox: SandboxConfig,
    ) -> Result<(Self, DebugStateResponse, Option<Vec<HostMutation>>), String> {
        let (target_mod_name, bare_proc) = match proc_name.split_once('.') {
            Some((m, p)) => (Some(m.trim().to_owned()), p.trim().to_owned()),
            None => (None, proc_name.trim().to_owned()),
        };
        if bare_proc.is_empty() {
            return Err("missing procedure name for debugging".to_owned());
        }

        let target_idx = if let Some(ref mname) = target_mod_name {
            modules
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(mname))
        } else {
            modules
                .iter()
                .position(|m| !m.kind.eq_ignore_ascii_case("class") && m.source.to_ascii_lowercase().contains(&bare_proc.to_ascii_lowercase()))
                .or_else(|| modules.iter().position(|m| !m.kind.eq_ignore_ascii_case("class")))
        }
        .ok_or_else(|| "no VBA module available for debugging".to_owned())?;

        let default_module = modules[target_idx].name.clone();
        let mut bp_set = HashSet::new();
        for bp in breakpoints {
            bp_set.insert((bp.module.trim().to_ascii_lowercase(), bp.line));
        }
        let mut module_sources = BTreeMap::new();
        for m in &modules {
            module_sources.insert(m.name.to_ascii_lowercase(), m.source.clone());
        }

        let specs: Vec<ModuleSpec> = modules
            .iter()
            .map(|m| ModuleSpec {
                name: m.name.clone(),
                kind: m.kind.clone(),
                source: m.source.clone(),
            })
            .collect();

        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (event_tx, event_rx) = mpsc::channel();

        let worker = thread::spawn(move || {
            let (modules, _) = match compile_modules(&specs) {
                Ok(ok) => ok,
                Err(e) => {
                    let _ = event_tx.send(WorkerEvent::Finished {
                        stopped_by_user: false,
                        immediate_output: Vec::new(),
                        mutations: Vec::new(),
                        error: Some(e),
                    });
                    return;
                }
            };
            let mut host = ExcelHost::new(snapshot, sandbox, IbisVbaHostVtable::none());
            host.debugger = Some(ChannelDebugger {
                breakpoints: bp_set,
                module_sources,
                default_module: default_module.clone(),
                start_paused,
                stopped_by_user: false,
                cmd_rx,
                event_tx: event_tx.clone(),
            });

            let classes: Vec<(&str, ibis_vba::Module)> = modules
                .iter()
                .filter(|m| m.kind.eq_ignore_ascii_case("class"))
                .map(|m| (m.name.as_str(), m.compiled.clone()))
                .collect();

            let target_mod = &modules[target_idx];
            let load_mod = |m: &ibis_vba::Module| {
                if classes.is_empty() {
                    m.load()
                } else {
                    m.load_with_classes(&classes)
                }
            };
            let mut main_session = match load_mod(&target_mod.compiled) {
                Ok(s) => s,
                Err(e) => {
                    let _ = event_tx.send(WorkerEvent::Finished {
                        stopped_by_user: false,
                        immediate_output: Vec::new(),
                        mutations: Vec::new(),
                        error: Some(e.message),
                    });
                    return;
                }
            };
            main_session.set_project_name(&target_mod.name);
            main_session.allow_host_project_entries();

            let mut peers: BTreeMap<String, Session> = BTreeMap::new();
            for (idx, m) in modules.iter().enumerate() {
                if idx == target_idx || m.kind.eq_ignore_ascii_case("class") {
                    continue;
                }
                match load_mod(&m.compiled) {
                    Ok(mut ps) => {
                        ps.set_project_name(&m.name);
                        ps.allow_host_project_entries();
                        peers.insert(m.name.to_ascii_lowercase(), ps);
                    }
                    Err(e) => {
                        let _ = event_tx.send(WorkerEvent::Finished {
                            stopped_by_user: false,
                            immediate_output: Vec::new(),
                            mutations: Vec::new(),
                            error: Some(format!("failed to load peer module {}: {}", m.name, e.message)),
                        });
                        return;
                    }
                }
            }

            let run_res = if peers.is_empty() {
                main_session.invoke_with_host(&bare_proc, &[], &mut host)
            } else {
                main_session.invoke_with_project(&bare_proc, &[], &mut peers, &mut host)
            };

            let stopped_by_user = host
                .debugger
                .as_ref()
                .is_some_and(|d| d.stopped_by_user);

            match run_res {
                Ok(eval) => {
                    let mutations = if stopped_by_user {
                        Vec::new()
                    } else {
                        host.mutations
                    };
                    let _ = event_tx.send(WorkerEvent::Finished {
                        stopped_by_user,
                        immediate_output: eval.immediate_output,
                        mutations,
                        error: None,
                    });
                }
                Err(err) => {
                    let _ = event_tx.send(WorkerEvent::Finished {
                        stopped_by_user,
                        immediate_output: Vec::new(),
                        mutations: Vec::new(),
                        error: if stopped_by_user {
                            None
                        } else {
                            Some(format!("Error {}: {}", err.number, err.message))
                        },
                    });
                }
            }
        });

        let mut sess = Self {
            cmd_tx,
            event_rx,
            worker: Some(worker),
            finished: false,
        };
        let (state, mutations) = sess.wait_for_state();
        Ok((sess, state, mutations))
    }

    pub(crate) fn step(
        &mut self,
        action_name: &str,
    ) -> (DebugStateResponse, Option<Vec<HostMutation>>) {
        if self.finished {
            return (
                DebugStateResponse {
                    status: "finished".to_owned(),
                    module: None,
                    procedure: None,
                    line: None,
                    locals: Vec::new(),
                    call_stack: Vec::new(),
                    immediate_output: Vec::new(),
                    error: None,
                    mutations_committed: 0,
                },
                None,
            );
        }
        let action = match action_name.trim().to_ascii_lowercase().as_str() {
            "step_in" | "step_into" | "stepinto" => DebugAction::StepInto,
            "step_over" | "stepover" => DebugAction::StepOver,
            "step_out" | "stepout" => DebugAction::StepOut,
            "continue" | "resume" => DebugAction::Continue,
            _ => DebugAction::Stop,
        };
        if self.cmd_tx.send(WorkerCmd::Action(action)).is_err() {
            self.finished = true;
            return (
                DebugStateResponse {
                    status: "stopped".to_owned(),
                    module: None,
                    procedure: None,
                    line: None,
                    locals: Vec::new(),
                    call_stack: Vec::new(),
                    immediate_output: Vec::new(),
                    error: None,
                    mutations_committed: 0,
                },
                None,
            );
        }
        self.wait_for_state()
    }

    pub(crate) fn eval(&mut self, expr: String) -> DebugEvalResponse {
        if self.finished {
            return DebugEvalResponse {
                ok: false,
                value: None,
                error: Some("debugger is not paused".to_owned()),
            };
        }
        if self.cmd_tx.send(WorkerCmd::Eval(expr)).is_err() {
            self.finished = true;
            return DebugEvalResponse {
                ok: false,
                value: None,
                error: Some("debugger worker exited".to_owned()),
            };
        }
        match self.event_rx.recv() {
            Ok(WorkerEvent::EvalResult(resp)) => resp,
            _ => {
                self.finished = true;
                DebugEvalResponse {
                    ok: false,
                    value: None,
                    error: Some("debugger stopped while evaluating expression".to_owned()),
                }
            }
        }
    }

    fn wait_for_state(&mut self) -> (DebugStateResponse, Option<Vec<HostMutation>>) {
        match self.event_rx.recv() {
            Ok(WorkerEvent::Paused {
                module,
                procedure,
                line,
                locals,
                call_stack,
            }) => (
                DebugStateResponse {
                    status: "paused".to_owned(),
                    module: Some(module),
                    procedure: Some(procedure),
                    line: Some(line),
                    locals,
                    call_stack,
                    immediate_output: Vec::new(),
                    error: None,
                    mutations_committed: 0,
                },
                None,
            ),
            Ok(WorkerEvent::Finished {
                stopped_by_user,
                immediate_output,
                mutations,
                error,
            }) => {
                self.finished = true;
                if let Some(handle) = self.worker.take() {
                    let _ = handle.join();
                }
                let status = if stopped_by_user {
                    "stopped"
                } else if error.is_some() {
                    "error"
                } else {
                    "finished"
                };
                let pending = if !stopped_by_user && error.is_none() && !mutations.is_empty() {
                    Some(mutations)
                } else {
                    None
                };
                (
                    DebugStateResponse {
                        status: status.to_owned(),
                        module: None,
                        procedure: None,
                        line: None,
                        locals: Vec::new(),
                        call_stack: Vec::new(),
                        immediate_output,
                        error,
                        mutations_committed: pending.as_ref().map_or(0, Vec::len),
                    },
                    pending,
                )
            }
            _ => {
                self.finished = true;
                (
                    DebugStateResponse {
                        status: "stopped".to_owned(),
                        module: None,
                        procedure: None,
                        line: None,
                        locals: Vec::new(),
                        call_stack: Vec::new(),
                        immediate_output: Vec::new(),
                        error: Some("debugger channel closed".to_owned()),
                        mutations_committed: 0,
                    },
                    None,
                )
            }
        }
    }
}
