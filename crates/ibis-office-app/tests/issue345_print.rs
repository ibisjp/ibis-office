// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #345 T17 (print): a workbook with 数式の表示 on, exported with `--export pdf`, prints a plain formula with the `@` Excel 365 shows (`=@A1:A3`). The text of the PDF is read with
//! poppler's `pdftotext`; where there is none the test does nothing.

use std::path::Path;
use std::process::Command;

#[test]
fn print_shows_the_at_of_a_plain_formula() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue345-print");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // `test/editing/xlsx-legacy-at.xlsx` with 数式の表示 (`showFormulas`) on.
    let file = dir.join("show-formulas.xlsx");
    std::fs::copy(root.join("test/editing/xlsx-legacy-at-show-formulas.xlsx"), &file).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(&file).output().expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let Ok(text) = Command::new("pdftotext").arg("-layout").arg(dir.join("show-formulas.pdf")).arg("-").output() else { return };
    let text = String::from_utf8_lossy(&text.stdout).to_string();
    assert!(text.contains("=@A1:A3"), "{text}");
    assert!(text.contains("=A1+1") && !text.contains("=@A1+1"), "{text}");
}
