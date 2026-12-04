// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #347 T19c (design: `tasks/doc/test-design/issue-347.md`): a command-line export of a file protected with a password says so in words and ends with a code that is not 0 (it showed the
//! marker the windows ask for the password by, `\u{1}needs-password`); the command line takes no password.

use std::path::Path;
use std::process::Command;

#[test]
fn export_of_a_protected_file_says_it_needs_a_password() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue347-export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for format in ["pdf", "png", "html"] {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", format, "--out-dir"]).arg(&dir).arg(root.join("test/editing/docx-encrypted.docx")).output().expect("the app runs");
        let said = String::from_utf8_lossy(&done.stderr).to_string();
        assert!(!done.status.success(), "{format}: ends with an error code");
        assert!(said.contains("password") && !said.contains('\u{1}') && !said.contains("needs-password"), "{format}: says so in words: {said:?}");
    }
}

/// GitHub issue #352 T16: the command line takes no password (it would stay in the process list and the shell history): a PDF with an open password says so in words and ends
/// with an error code, as a protected .docx does.
#[test]
fn export_of_a_pdf_with_an_open_password_says_it_needs_the_app() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue352-export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = root.join("crates/ibis-pdf/tests/fixtures/password/aes-256.pdf");
    for format in ["png", "pdf", "txt", "md", "html"] {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", format, "--out-dir"]).arg(&dir).arg(&file).output().expect("the app runs");
        let said = String::from_utf8_lossy(&done.stderr).to_string();
        assert!(!done.status.success() && said.contains("password") && said.contains("open it in ibisOffice") && !said.contains('\u{1}'), "{format}: {said:?}");
    }
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "png", "--password", "user1", "--out-dir"]).arg(&dir).arg(&file).output().expect("the app runs");
    assert!(!done.status.success(), "there is no --password");
}

/// GitHub issue #352: a PDF that only the owner restricts (it opens without a password) is exported as far as its rights go: not the text or the page pictures when copying and
/// printing are not allowed; the same file with no restriction is exported.
#[test]
fn export_keeps_to_what_the_pdf_allows() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue352-rights");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let restricted = root.join("crates/ibis-pdf/tests/fixtures/password/restricted-owner-only-aes-256.pdf");
    let run = |format: &str, file: &Path| Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", format, "--out-dir"]).arg(&dir).arg(file).output().expect("the app runs");
    for format in ["txt", "md", "html"] {
        let refused = run(format, &restricted);
        assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("does not allow copying"), "{format}: {:?}", String::from_utf8_lossy(&refused.stderr));
    }
    for format in ["png", "pdf"] {
        let refused = run(format, &restricted);
        assert!(!refused.status.success() && String::from_utf8_lossy(&refused.stderr).contains("does not allow printing"), "{format}: {:?}", String::from_utf8_lossy(&refused.stderr));
    }
    let free = root.join("crates/ibis-pdf/tests/fixtures/password/aes-256-owner-only.pdf");
    let done = run("txt", &free);
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    assert!(std::fs::read_to_string(dir.join("aes-256-owner-only.txt")).expect("the text").contains("Password text 0352"));
    let done = run("png", &free);
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
}

/// What the command line prints about a protected file the program cannot read (an OpenDocument file with a password, a legacy file with an unknown cipher) is English: no Japanese
/// goes to a terminal.
#[test]
fn the_command_line_says_a_file_it_cannot_decrypt_in_english() {
    if !["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some()) { return; }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue347-english");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "png", "--out-dir"]).arg(&dir).arg(root.join("test/editing/odf-encrypted.ods")).output().expect("the app runs");
    let said = String::from_utf8_lossy(&done.stderr).to_string();
    assert!(!done.status.success() && said.contains("OpenDocument"), "{said:?}");
    assert!(said.chars().all(|c| (c as u32) < 0x2E80), "no Japanese on a terminal: {said:?}");
}
