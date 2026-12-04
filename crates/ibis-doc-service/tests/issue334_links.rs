// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #334: a link placed where the save's temporary file goes (`.<name>.ibis-saving`) must not carry the write out of the allowed folder, and a link that
//! leads nowhere is not "a new file name". A test that cannot make a link (Windows without the privilege) returns at once.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::json;

fn editing(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing").join(name)
}

/// A folder of its own under `target/`, with `docx-report.docx` in an allowed folder `allowed` and an `outside` folder that is not allowed.
fn sandbox(test: &str) -> (PathBuf, PathBuf) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("allowed")).unwrap();
    std::fs::create_dir_all(root.join("outside")).unwrap();
    std::fs::copy(editing("docx-report.docx"), root.join("allowed/docx-report.docx")).unwrap();
    let root = root.canonicalize().unwrap();
    (root.join("allowed"), root.join("outside"))
}

/// A file link `link` to `to`, `false` when the system does not let this process make one.
fn link(to: &Path, link: &Path) -> bool {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(to, link).is_ok()
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(to, link).is_ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (to, link);
        false
    }
}

fn opened(allowed: &Path) -> (Service, String) {
    let mut s = Service::new(&[allowed.to_path_buf()], false, Limits::default());
    let r = s.call("app_open_document", &json!({ "path": allowed.join("docx-report.docx").to_string_lossy() })).unwrap();
    let id = r["document_id"].as_str().unwrap().to_string();
    (s, id)
}

#[test]
fn a_link_where_the_temporary_file_goes_does_not_carry_the_write_outside() {
    let (allowed, outside) = sandbox("issue334_temp_link");
    let victim = outside.join("victim.txt");
    std::fs::write(&victim, b"not a document: it must stay as it is").unwrap();
    if !link(&victim, &allowed.join(".copy.docx.ibis-saving")) {
        eprintln!("SKIPPED: this system does not let the process make a link");
        return;
    }
    let (mut s, id) = opened(&allowed);
    let target = allowed.join("copy.docx");
    let saved = s.call("app_save_document", &json!({ "document_id": id, "path": target.to_string_lossy() })).unwrap();
    assert_eq!(saved["saved"], true);
    assert_eq!(std::fs::read(&victim).unwrap(), b"not a document: it must stay as it is", "the file outside the allowed folder is as it was");
    assert!(std::fs::metadata(&target).unwrap().len() > 1000, "the copy was written");
    assert!(std::fs::symlink_metadata(allowed.join(".copy.docx.ibis-saving")).is_err(), "no temporary file is left");
}

#[test]
fn a_link_that_leads_nowhere_is_not_a_new_file_name() {
    let (allowed, outside) = sandbox("issue334_broken_link");
    // Its target is outside the allowed folder and is not there: a write through it would make the file out there.
    let missing = outside.join("made-by-the-save.docx");
    if !link(&missing, &allowed.join("new.docx")) {
        eprintln!("SKIPPED: this system does not let the process make a link");
        return;
    }
    let (mut s, id) = opened(&allowed);
    let e = s.call("app_save_document", &json!({ "document_id": id, "path": allowed.join("new.docx").to_string_lossy() })).unwrap_err();
    assert_eq!(e.code, "not_allowed_path", "{e:?}");
    assert!(!missing.exists(), "nothing was made outside the allowed folder");
}
