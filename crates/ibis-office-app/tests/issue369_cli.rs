// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #369 T12 (design: `tasks/doc/test-design/issue-369.md`), the entry I2 by the CLI: `ibisOffice --export pdf` of a DICOM file whose JPEG 2000 says 20000 x 20000 ends
//! in 10 seconds, with success or a failure with a reason, and allocates nothing of the declared size (a decoding of 400 million pixels does not end in 10 s here).

#[path = "../../ibis-formats/tests/dicom_cases/mod.rs"]
mod dicom_cases;
mod first_start;

use std::path::Path;
use std::process::Command;

#[test]
fn issue369_t12_cli_export_of_a_dicom_that_says_a_huge_size_ends_in_time() {
    first_start::warm(env!("CARGO_BIN_EXE_ibisOffice"), "-V");
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue369-cli");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("huge.dcm");
    std::fs::write(&file, dicom_cases::dicom_j2k_declaring(20000, 20000)).unwrap();
    let (code, _out, err) = dicom_cases::run_within(Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(&file), 10)
        .expect("the export ends in 10 s");
    let code = code.expect("the program ended by itself (not by a signal or an abort)");
    if code == 0 {
        let pdf = std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "pdf"));
        assert!(pdf, "success writes the PDF");
    } else {
        assert!(!err.trim().is_empty(), "a failure says why (exit {code})");
        assert!(!err.contains("panicked"), "a failure is not a panic: {err}");
    }
}
