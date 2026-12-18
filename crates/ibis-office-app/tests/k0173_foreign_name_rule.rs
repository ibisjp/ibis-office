// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0173 T90-T94 rule tests (`tasks/doc/test-design/K0173-foreign-format-name-save.md`).
//!
//! - T90: Every extension collected from `Kind::OPENABLE_EXTENSIONS`, `docx_convert`, `TEXT_TABLE_EXTENSIONS`,
//!   xml/json/log/lawtext, and format `save_formats` matches the hardcoded design table in `save_format::open_policy`.
//! - T91: No scattered hardcoded extension rename lists outside `save_format.rs` (`editor.rs` / `scenario.rs` never rename on open).
//! - T92: Every open & save entry (`open_read`, `apply_opened`, `save`, `save_then`, `save_dialog_name`, `host_save`, `open_host_dialog`, `tools_app::save_document`) uses `save_format::{open_policy, can_overwrite_name, proposed_save_name}`.
//! - T93: `Overwrite` / `AskSaveAs` agrees with `save_format::choose` and `writable_extensions`.
//! - T94: R4 notice keys (`file.save-as-new-format.{title,message}`) exist in all 19 languages with `{name}`, `{from}`, `{ext}`, and `unkept` keys exist in all 19 languages.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use ibis_formats::Kind;
use ibis_formats::save_format::{OpenPolicy, SaveFacts, can_overwrite_name, choose, open_policy, own_extension, proposed_save_name, writable_extensions};

#[path = "production_source/mod.rs"]
mod production_source;
use production_source::production;

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            let skip = ["tests", "target", "examples", "gpui-android", "gpui-ios", "ibis-office-updater", "ibis-appimage"];
            if !skip.iter().any(|n| name == *n) {
                rust_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
            out.push(path);
        }
    }
}

/// Hardcoded design table (K0173 design §1 + post-design `epub`, `oas`, `oa2`).
/// Never derived from implementation constants so additions or regressions fail loudly.
fn design_table() -> Vec<(&'static str, SaveFacts, &'static str, OpenPolicy, &'static str)> {
    let doc = SaveFacts { kind: Kind::Document, marp: false, law: false };
    let doc_law = SaveFacts { kind: Kind::Document, marp: false, law: true };
    let book = SaveFacts { kind: Kind::Workbook, marp: false, law: false };
    let deck = SaveFacts { kind: Kind::Presentation, marp: false, law: false };
    let marp = SaveFacts { kind: Kind::Presentation, marp: true, law: false };
    let pdf = SaveFacts { kind: Kind::Pdf, marp: false, law: false };
    let diag = SaveFacts { kind: Kind::Diagram, marp: false, law: false };

    vec![
        // Native / existing writable
        ("docx", doc, "sample.docx", OpenPolicy::Overwrite, "sample.docx"),
        ("docm", doc, "sample.docm", OpenPolicy::Overwrite, "sample.docm"),
        ("xlsx", book, "sample.xlsx", OpenPolicy::Overwrite, "sample.xlsx"),
        ("xlsm", book, "sample.xlsm", OpenPolicy::Overwrite, "sample.xlsm"),
        ("pptx", deck, "sample.pptx", OpenPolicy::Overwrite, "sample.pptx"),
        ("pptm", deck, "sample.pptm", OpenPolicy::Overwrite, "sample.pptm"),
        ("ppsx", deck, "sample.ppsx", OpenPolicy::Overwrite, "sample.ppsx"),
        ("ppsm", deck, "sample.ppsm", OpenPolicy::Overwrite, "sample.ppsm"),
        ("vsdx", diag, "sample.vsdx", OpenPolicy::Overwrite, "sample.vsdx"),
        // Writable foreign formats (K0173 R2: overwrite in place)
        ("odt", doc, "sample.odt", OpenPolicy::Overwrite, "sample.odt"),
        ("xls", book, "sample.xls", OpenPolicy::Overwrite, "sample.xls"),
        ("ods", book, "sample.ods", OpenPolicy::Overwrite, "sample.ods"),
        ("odp", deck, "sample.odp", OpenPolicy::Overwrite, "sample.odp"),
        // Markdown / text tables (D5)
        ("md", doc, "sample.md", OpenPolicy::Overwrite, "sample.md"),
        ("markdown", doc, "sample.markdown", OpenPolicy::Overwrite, "sample.markdown"),
        ("md", marp, "deck.md", OpenPolicy::Overwrite, "deck.md"),
        ("markdown", marp, "deck.markdown", OpenPolicy::Overwrite, "deck.markdown"),
        ("csv", book, "sample.csv", OpenPolicy::Overwrite, "sample.csv"),
        ("tsv", book, "sample.tsv", OpenPolicy::Overwrite, "sample.tsv"),
        ("tab", book, "sample.tab", OpenPolicy::Overwrite, "sample.tab"),
        // Templates (OOXML + D1 legacy/ODF)
        ("dotx", doc, "sample.dotx", OpenPolicy::NewFromTemplate, "sample.dotx"),
        ("dotm", doc, "sample.dotm", OpenPolicy::NewFromTemplate, "sample.dotm"),
        ("xltx", book, "sample.xltx", OpenPolicy::NewFromTemplate, "sample.xltx"),
        ("xltm", book, "sample.xltm", OpenPolicy::NewFromTemplate, "sample.xltm"),
        ("potx", deck, "sample.potx", OpenPolicy::NewFromTemplate, "sample.potx"),
        ("potm", deck, "sample.potm", OpenPolicy::NewFromTemplate, "sample.potm"),
        ("dot", doc, "sample.dot", OpenPolicy::NewFromTemplate, "sample.dot"),
        ("pot", deck, "sample.pot", OpenPolicy::NewFromTemplate, "sample.pot"),
        ("ott", doc, "sample.ott", OpenPolicy::NewFromTemplate, "sample.ott"),
        ("otp", deck, "sample.otp", OpenPolicy::NewFromTemplate, "sample.otp"),
        ("ots", book, "sample.ots", OpenPolicy::NewFromTemplate, "sample.ots"),
        // Unwritable imported formats (AskSaveAs)
        ("hwp", doc, "hancom.hwp", OpenPolicy::AskSaveAs("docx"), "hancom.docx"),
        ("hwpx", doc, "hancom-sample.hwpx", OpenPolicy::AskSaveAs("docx"), "hancom-sample.docx"),
        ("epub", doc, "book.epub", OpenPolicy::AskSaveAs("docx"), "book.docx"),
        ("wpd", doc, "letter.wpd", OpenPolicy::AskSaveAs("docx"), "letter.docx"),
        ("wp6", doc, "memo.wp6", OpenPolicy::AskSaveAs("docx"), "memo.docx"),
        ("doc", doc, "legacy.doc", OpenPolicy::AskSaveAs("docx"), "legacy.docx"),
        ("rtf", doc, "note.rtf", OpenPolicy::AskSaveAs("docx"), "note.docx"),
        ("txt", doc, "plain.txt", OpenPolicy::AskSaveAs("docx"), "plain.docx"),
        ("text", doc, "plain.text", OpenPolicy::AskSaveAs("docx"), "plain.docx"),
        ("log", doc, "app.log", OpenPolicy::AskSaveAs("docx"), "app.docx"),
        ("html", doc, "page.html", OpenPolicy::AskSaveAs("docx"), "page.docx"),
        ("htm", doc, "page.htm", OpenPolicy::AskSaveAs("docx"), "page.docx"),
        ("ppt", deck, "legacy.ppt", OpenPolicy::AskSaveAs("pptx"), "legacy.pptx"),
        ("pps", deck, "show.pps", OpenPolicy::AskSaveAs("pptx"), "show.pptx"),
        ("xlsb", book, "binary.xlsb", OpenPolicy::AskSaveAs("xlsx"), "binary.xlsx"),
        ("xlk", book, "backup.xlk", OpenPolicy::AskSaveAs("xlsx"), "backup.xlsx"),
        ("json", book, "table.json", OpenPolicy::AskSaveAs("xlsx"), "table.xlsx"),
        ("eml", doc, "mail.eml", OpenPolicy::AskSaveAs("docx"), "mail.docx"),
        // XML view vs Law XML / Lawtext (D4)
        ("xml", doc, "invoice.xml", OpenPolicy::AskSaveAs("docx"), "invoice.docx"),
        ("xml", doc_law, "statute.xml", OpenPolicy::Overwrite, "statute.xml"),
        ("lawtext", doc_law, "statute.lawtext", OpenPolicy::Overwrite, "statute.lawtext"),
        ("txt", doc_law, "statute.law.txt", OpenPolicy::Overwrite, "statute.law.txt"),
        // Fixed-layout / foreign read-only
        ("pdf", pdf, "manual.pdf", OpenPolicy::ReadOnly, "manual.pdf"),
        ("xdw", pdf, "scan.xdw", OpenPolicy::ReadOnly, "scan.xdw"),
        ("xbd", pdf, "binder.xbd", OpenPolicy::ReadOnly, "binder.xbd"),
        ("ofd", pdf, "doc.ofd", OpenPolicy::ReadOnly, "doc.ofd"),
        ("xps", pdf, "doc.xps", OpenPolicy::ReadOnly, "doc.xps"),
        ("oxps", pdf, "doc.oxps", OpenPolicy::ReadOnly, "doc.oxps"),
        ("jtd", doc, "ichitaro.jtd", OpenPolicy::ReadOnly, "ichitaro.jtd"),
        ("jtt", doc, "ichitaro.jtt", OpenPolicy::ReadOnly, "ichitaro.jtt"),
        ("jttc", doc, "ichitaro.jttc", OpenPolicy::ReadOnly, "ichitaro.jttc"),
        ("oas", doc, "oasys.oas", OpenPolicy::ReadOnly, "oasys.oas"),
        ("oa2", doc, "oasys.oa2", OpenPolicy::ReadOnly, "oasys.oa2"),
    ]
}

#[test]
fn t90_every_known_extension_matches_design_table() {
    let table = design_table();
    let covered: BTreeSet<&str> = table.iter().map(|(ext, ..)| *ext).collect();

    // 1. Every extension in `Kind::OPENABLE_EXTENSIONS` must be explicitly in the design table.
    let mut missing = Vec::new();
    for &ext in Kind::OPENABLE_EXTENSIONS {
        if !covered.contains(ext) {
            missing.push(format!("OPENABLE_EXTENSIONS: {ext}"));
        }
    }
    // 2. Every extension in `TEXT_TABLE_EXTENSIONS` must be in the design table.
    for &ext in ibis_formats::TEXT_TABLE_EXTENSIONS {
        if !covered.contains(ext) {
            missing.push(format!("TEXT_TABLE_EXTENSIONS: {ext}"));
        }
    }
    // 3. Every `docx_convert` extension must be in the design table.
    for ext in ["txt", "text", "rtf", "doc", "html", "htm", "odt", "md", "markdown", "pdf"] {
        assert!(ibis_formats::docx_convert::DocxConvertFormat::from_extension(ext).is_some(), "docx_convert should recognize {ext}");
        if !covered.contains(ext) {
            missing.push(format!("docx_convert: {ext}"));
        }
    }
    assert!(missing.is_empty(), "new extension(s) missing from K0173 T90 design table:\n{}", missing.join("\n"));

    // 4. Every row in the design table must match `open_policy`, `can_overwrite_name`, and `proposed_save_name`.
    for (ext, facts, file_name, expected_policy, expected_proposed) in table {
        let got = open_policy(facts, file_name);
        assert_eq!(got, expected_policy, "T90 open_policy mismatch for {ext} ({file_name}, {facts:?})");
        assert_eq!(can_overwrite_name(facts, file_name), expected_policy == OpenPolicy::Overwrite, "T90 can_overwrite_name mismatch for {file_name}");
        assert_eq!(proposed_save_name(facts, file_name), expected_proposed, "T90 proposed_save_name mismatch for {file_name}");
        // Case-insensitivity check: uppercase extension produces the same policy.
        let upper = file_name.to_ascii_uppercase();
        assert_eq!(open_policy(facts, &upper), expected_policy, "T90 uppercase policy mismatch for {upper}");
    }
}

#[test]
fn t91_single_extension_policy_no_scattered_rename_lists() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    rust_files(crates, &mut files);
    let mut violations = Vec::new();
    for file in files {
        let rel = file.strip_prefix(crates).unwrap().to_string_lossy().replace('\\', "/");
        if rel == "ibis-formats/src/save_format.rs" || rel == "ibis-formats/src/lib.rs" || rel == "ibis-doc-model/src/document_types.rs" {
            continue;
        }
        let text = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
        for (line_no, line) in production(&text) {
            let trimmed = line.trim();
            if trimmed.starts_with("//") {
                continue;
            }
            // No hardcoded mixed list combining unwritable & writable foreign extensions outside `save_format.rs`.
            if (trimmed.contains("\"hwpx\"") && trimmed.contains("\"odt\""))
                || trimmed.contains("[\"xls\", \"ods\"")
                || trimmed.contains("[\"ppt\", \"pps\", \"pot\", \"odp\"")
            {
                violations.push(format!("{rel}:{line_no}: hardcoded foreign extension list: {trimmed}"));
            }
            // `editor.rs` and `scenario.rs` must not synthesize a renamed stem on open.
            if (rel == "ibis-office-shell/src/editor.rs" || rel == "ibis-office-shell/src/scenario.rs")
                && (trimmed.contains("format!(\"{stem}.{extension}\")")
                    || trimmed.contains("format!(\"{stem}.pptx\")")
                    || trimmed.contains("format!(\"{}.docx\""))
            {
                violations.push(format!("{rel}:{line_no}: open-time rename outside save_format: {trimmed}"));
            }
        }
    }
    assert!(violations.is_empty(), "T91 scattered extension/rename logic found:\n{}", violations.join("\n"));
}

#[test]
fn t92_every_open_and_save_entry_uses_open_policy() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let checks: &[(&str, &[&str])] = &[
        ("ibis-office-shell/src/editor.rs", &["ibis_formats::save_format::open_policy("]),
        ("ibis-office-shell/src/scenario.rs", &["ibis_formats::save_format::open_policy("]),
        (
            "ibis-office-shell/src/save.rs",
            &[
                "ibis_formats::save_format::open_policy(",
                "ibis_formats::save_format::can_overwrite_name(",
                "ibis_formats::save_format::proposed_save_name(",
            ],
        ),
        ("ibis-office-shell/src/host_editor.rs", &["ibis_formats::save_format::can_overwrite_name("]),
        (
            "ibis-office-shell/src/host_file_dialog.rs",
            &[
                "ibis_formats::save_format::can_overwrite_name(",
                "ibis_formats::save_format::proposed_save_name(",
            ],
        ),
        (
            "ibis-doc-service/src/tools_app.rs",
            &[
                "ibis_formats::save_format::open_policy(",
                "ibis_formats::save_format::proposed_save_name(",
            ],
        ),
    ];
    for (rel, needles) in checks {
        let path = crates.join(rel);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {rel}: {e}"));
        for &needle in *needles {
            assert!(text.contains(needle), "T92 {rel} must route through `{needle}`");
        }
    }
}

#[test]
fn t93_writable_policy_agrees_with_save_formats_and_choose() {
    for (ext, facts, file_name, expected_policy, _) in design_table() {
        let writable = writable_extensions(facts);
        match expected_policy {
            OpenPolicy::Overwrite => {
                assert!(choose(facts, file_name).is_ok(), "T93 Overwrite format {file_name} must be accepted by save_format::choose");
                assert!(
                    writable.contains(&ext) || file_name.ends_with(".law.txt"),
                    "T93 Overwrite extension {ext} ({file_name}) must be in writable_extensions({facts:?}): {writable:?}"
                );
            }
            OpenPolicy::AskSaveAs(target_ext) => {
                assert_eq!(target_ext, own_extension(facts.kind), "T93 AskSaveAs target must be own_extension for {file_name}");
                assert!(choose(facts, file_name).is_err(), "T93 AskSaveAs format {file_name} must be refused by save_format::choose");
                assert!(!writable.contains(&ext), "T93 AskSaveAs extension {ext} ({file_name}) must NOT be in writable_extensions({facts:?}): {writable:?}");
            }
            OpenPolicy::ReadOnly | OpenPolicy::NewFromTemplate => {}
        }
    }
}

#[test]
fn t94_notice_i18n_keys_exist_in_all_languages_with_placeholders() {
    let i18n_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ibis-office-base/i18n");
    let mut langs: Vec<String> = std::fs::read_dir(&i18n_root)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    langs.sort();
    assert_eq!(langs.len(), ibis_office_base::i18n::Language::ALL.len(), "expected all i18n languages, got {langs:?}");

    for lang in &langs {
        let read_tsv = |file: &str| -> BTreeMap<String, String> {
            let text = std::fs::read_to_string(i18n_root.join(lang).join(file)).unwrap();
            text.lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect()
        };
        let shell = read_tsv("shell.tsv");
        let title = shell.get("file.save-as-new-format.title").unwrap_or_else(|| panic!("{lang}/shell.tsv missing file.save-as-new-format.title"));
        assert!(!title.trim().is_empty(), "{lang}: empty title");
        let msg = shell.get("file.save-as-new-format.message").unwrap_or_else(|| panic!("{lang}/shell.tsv missing file.save-as-new-format.message"));
        for ph in ["{name}", "{from}", "{ext}"] {
            assert!(msg.contains(ph), "{lang}/shell.tsv file.save-as-new-format.message missing placeholder {ph}: {msg}");
        }

        let xlsx = read_tsv("xlsx.tsv");
        for k in ["xlsx.ods-unkept.sparklines", "xlsx.ods-unkept.pivot-tables", "xlsx.xls-unkept.cells-out-of-range", "xlsx.xls-unkept.sparklines", "xlsx.xls-unkept.tables"] {
            assert!(xlsx.get(k).is_some_and(|v| !v.trim().is_empty()), "{lang}/xlsx.tsv missing {k}");
        }

        let pptx = read_tsv("pptx.tsv");
        for k in ["pptx.odp-unkept.transitions", "pptx.odp-unkept.comments"] {
            assert!(pptx.get(k).is_some_and(|v| !v.trim().is_empty()), "{lang}/pptx.tsv missing {k}");
        }
    }
}
