// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #246, the rest (`tasks/doc/test-design/issue-246-rest.md`, RT1-RT5): the screens reach the four medical parts through the one
//! implementation each has in `ibis_formats` (no second writer, reader or check in the screens' code), the export asks where to write in the one
//! place every export does (`ask_path`), and the menu lines have their words in every language.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The screens' code (not their tests), without comments: (file, code).
fn screens_code() -> Vec<(PathBuf, String)> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n != "tests") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    for krate in ["ibis-office-shell", "ibis-office-docx", "ibis-office-xlsx", "ibis-office-pptx"] {
        walk(&root().join("crates").join(krate).join("src"), &mut files);
    }
    files
        .into_iter()
        .map(|f| {
            let code = std::fs::read_to_string(&f).unwrap_or_default().lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
            (f, code)
        })
        .collect()
}

fn files_with(code: &[(PathBuf, String)], needle: &str) -> Vec<PathBuf> {
    code.iter().filter(|(_, c)| c.contains(needle)).map(|(f, _)| f.clone()).collect()
}

/// RT1 (R32): the document screen writes the Bundle with `ibis_formats::fhir::flow_to_fhir_bundle_json`, and the code that calls it asks where to
/// write through `ask_path` (the one place of every export: a signed file's warning, the refusal of the format).
#[test]
fn rt1_the_fhir_export_is_the_one_writer_asked_through_ask_path() {
    let code = screens_code();
    let callers = files_with(&code, "flow_to_fhir_bundle_json(");
    assert!(!callers.is_empty(), "RT1: a screen calls flow_to_fhir_bundle_json");
    for f in &callers {
        let text = &code.iter().find(|(p, _)| p == f).unwrap().1;
        assert!(text.contains("ask_path"), "RT1: {} asks where to write through ask_path / ask_path_as", f.display());
    }
    assert!(files_with(&code, "\"resourceType\"").is_empty(), "RT1: no screen writes FHIR JSON of its own: {:?}", files_with(&code, "\"resourceType\""));
}

/// RT2 (R32): the master is read by `ibis_formats::uke::MedicalMasterIndex` (one reader of the CSV and the TSV).
#[test]
fn rt2_the_master_is_read_by_the_one_reader() {
    let code = screens_code();
    assert!(!files_with(&code, "MedicalMasterIndex").is_empty(), "RT2: a screen uses MedicalMasterIndex");
}

/// RT3 (R32): the check is `ibis_formats`'s medical audit (`audit_medical_…`), not a list of eras or variant characters of the screen's own.
#[test]
fn rt3_the_check_is_the_one_audit() {
    let code = screens_code();
    assert!(!files_with(&code, "audit_medical").is_empty(), "RT3: a screen calls ibis_formats' audit_medical_…");
    let own: Vec<_> = code.iter().filter(|(_, c)| c.contains("\"令和\"") || c.contains("\"平成\"") || c.contains("\"昭和\"")).map(|(f, _)| f.clone()).collect(); // i18n-ok（和暦の元号を探す試験）
    assert!(own.is_empty(), "RT3: no screen lists the eras itself: {own:?}");
}

/// RT4 (R32): the dialog reads the profile with `DicomAnonymizationProfile::from_json…` and parses no JSON of its own.
#[test]
fn rt4_the_profile_is_read_by_the_one_reader() {
    let dialog = std::fs::read_to_string(root().join("crates/ibis-office-shell/src/dicom_dialog.rs")).unwrap();
    let code: String = dialog.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
    assert!(code.contains("DicomAnonymizationProfile::from_json"), "RT4: the dialog reads the profile with the library's reader");
    assert!(!code.contains("serde_json::from"), "RT4: the dialog parses no JSON of its own");
    assert!(code.contains("\"dicom-load-profile\""), "RT4: the button's id");
}

/// RT5 (R33): the three menu lines have their words in every language's tables, ending with … (they ask for a file or show more).
#[test]
fn rt5_the_menu_lines_have_words_in_every_language() {
    let i18n = root().join("crates/ibis-office-base/i18n");
    let languages: Vec<PathBuf> = std::fs::read_dir(&i18n).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    assert!(languages.len() >= 20, "the 20 languages: {}", languages.len());
    for id in ["docx.export-fhir-json", "xlsx.apply-medical-master", "xlsx.medical-data-check"] {
        for dir in &languages {
            let mut found = None;
            for table in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "tsv")) {
                let text = std::fs::read_to_string(&table).unwrap_or_default();
                if let Some(line) = text.lines().find(|l| l.split('\t').next() == Some(id)) {
                    found = Some(line.split('\t').nth(1).unwrap_or("").to_string());
                }
            }
            let words = found.unwrap_or_else(|| panic!("RT5: {} has no words for {id}", dir.display()));
            assert!(!words.trim().is_empty() && words.trim_end().ends_with('…'), "RT5: {}: {id} = {words:?} (ends with …)", dir.display());
            if id == "docx.export-fhir-json" {
                assert!(words.contains("FHIR"), "RT5: {}: the line names FHIR: {words}", dir.display());
            }
        }
    }
}
