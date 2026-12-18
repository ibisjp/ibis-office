// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #369 T12 (design: `tasks/doc/test-design/issue-369.md`), the entry I2 by MCP: `app_open_document` of a DICOM file whose JPEG 2000 says 20000 x 20000 (called through
//! the service's `--call`) ends in 10 seconds with a result or an error with a reason, never a panic.

#[path = "../../ibis-formats/tests/dicom_cases/mod.rs"]
mod dicom_cases;
#[path = "../../ibis-office-app/tests/first_start/mod.rs"]
mod first_start;

use std::path::Path;
use std::process::Command;

#[test]
fn issue369_t12_mcp_open_of_a_dicom_that_says_a_huge_size_ends_in_time() {
    first_start::warm(env!("CARGO_BIN_EXE_ibisOffice-mcp"), "--help");
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/mcp-tests/i369");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("huge.dcm"), dicom_cases::dicom_j2k_declaring(20000, 20000)).unwrap();
    let dir = dir.canonicalize().unwrap();
    let (code, out, err) = dicom_cases::run_within(
        Command::new(env!("CARGO_BIN_EXE_ibisOffice-mcp")).arg("--allow-dir").arg(&dir).args(["--call", "app_open_document", "--args", r#"{"path":"huge.dcm"}"#]),
        10,
    )
    .expect("the call ends in 10 s");
    let code = code.expect("the service ended by itself (not by a signal or an abort)");
    assert!(!err.contains("panicked"), "not a panic: {err}");
    if code == 0 {
        assert!(!out.trim().is_empty(), "a result on standard output");
    } else {
        assert!(!err.trim().is_empty(), "an error with a reason (exit {code})");
    }
    eprintln!("exit {code}\n{out}\n{err}");
}
