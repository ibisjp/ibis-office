// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The scenario runner under another name is still a test run. A runner copied to `scen-new.exe` was taken for the app by its name: its PDF scenarios started the runner again with `--export`, that ran
//! scenarios which did the same, to 40 processes and 25 GB, and Word and the browser could be started (2026-12-16).
use crate::shell::{external, file_actions};
use std::process::Command;

/// Set in the runner that the scenario starts under another name: there it looks at the gate.
const CHILD: &str = "IBIS_RENAMED_RUNNER_CHILD";
const NAME: &str = "shell::renamed_runner_starts_neither_itself_nor_another_app";

pub(crate) fn all() -> Vec<(&'static str, fn())> {
    vec![(NAME, renamed as fn())]
}

fn renamed() {
    if std::env::var_os(CHILD).is_some() {
        assert!(external::running_under_test(), "a test run by the runner's own mark");
        assert!(!external::may_launch(|| "url https://example.com".into()), "nothing outside is started");
        let current = std::env::current_exe().unwrap();
        assert_ne!(file_actions::export_program().ok(), Some(current), "the runner is not the program that exports");
        return;
    }
    let dir = crate::test_support::private_dir("renamed-runner");
    let runner = dir.join(if cfg!(windows) { "office.exe" } else { "office" });
    let current = std::env::current_exe().unwrap();
    // (The runner is hundreds of megabytes; a folder on another disk takes a copy.)
    if std::fs::hard_link(&current, &runner).is_err() {
        std::fs::copy(&current, &runner).expect("the runner under another name");
    }
    let start = |args: &[&str]| {
        // Without the switch that would make any program a test run.
        let out = Command::new(&runner).args(args).env_remove("IBIS_HEADLESS").env(CHILD, "1").output().expect("the runner starts");
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
    };
    // What the export gives its child: no scenario is run.
    let (code, said) = start(&["--export", "pdf", NAME]);
    assert!(code == Some(2) && !said.contains("running"), "--export: {code:?} {said}");
    let (code, said) = start(&[NAME]);
    assert!(code == Some(0) && said.contains("1 passed"), "the gate in the renamed runner: {code:?} {said}");
    let _ = std::fs::remove_file(&runner);
}
