// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #358 T13 (design: `tasks/doc/test-design/issue-358.md`): `app_export_document` with `format: png` passes `dpi` and `width` to the program (`--dpi`, `--width`) and, with neither,
//! passes neither, so the program's own rule (the page's inches times the resolution of the settings) decides. The program is a stand-in that writes the arguments it was given into the picture it makes.

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use serde_json::{Value, json};

fn sandbox(test: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(test);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/pptx-plan.pptx"), dir.join("pptx-plan.pptx")).unwrap();
    dir.canonicalize().unwrap()
}

fn stand_in(dir: &Path) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let program = dir.join("fake-ibisoffice.sh");
        std::fs::write(&program, "#!/bin/sh\nout=$4\nprintf '%s\n' \"$@\" > \"$out/export-01.png\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        program
    }
    #[cfg(not(unix))]
    {
        let program = dir.join("fake-ibisoffice.bat");
        std::fs::write(&program, "@echo off\r\nset out=%~4\r\necho %* > \"%out%\\export-01.png\"\r\n").unwrap();
        program
    }
}

fn exported(s: &mut Service, dir: &Path, id: &str, extra: Value) -> Result<String, String> {
    let mut args = json!({ "document_id": id, "format": "png", "path": dir.join("out.png").to_string_lossy(), "overwrite": true });
    for (k, v) in extra.as_object().unwrap() {
        args[k] = v.clone();
    }
    s.call("app_export_document", &args).map_err(|e| e.code.to_string())?;
    Ok(String::from_utf8_lossy(&std::fs::read(dir.join("out-01.png")).unwrap()).into_owned())
}

#[test]
fn issue358_mcp_export_png_size() {
    if ibis_doc_model::test_fixture::folder("editing").is_none() { return; }
    let dir = sandbox("issue358_mcp");
    let mut s = Service::new(&[dir.clone()], false, Limits::default());
    s.set_exporter(Some(stand_in(&dir)));
    let id = s.call("app_open_document", &json!({ "path": dir.join("pptx-plan.pptx").to_string_lossy() })).unwrap()["document_id"].as_str().unwrap().to_string();
    let plain = exported(&mut s, &dir, &id, json!({})).unwrap();
    assert!(!plain.contains("--dpi") && !plain.contains("--width"), "neither given: {plain}");
    let dpi = exported(&mut s, &dir, &id, json!({ "dpi": 96 })).unwrap();
    assert!(dpi.contains("--dpi") && dpi.contains("96") && !dpi.contains("--width"), "{dpi}");
    let width = exported(&mut s, &dir, &id, json!({ "width": 1000 })).unwrap();
    assert!(width.contains("--width") && width.contains("1000") && !width.contains("--dpi"), "{width}");
    assert_eq!(exported(&mut s, &dir, &id, json!({ "dpi": 0 })).unwrap_err(), "invalid_argument");
}
