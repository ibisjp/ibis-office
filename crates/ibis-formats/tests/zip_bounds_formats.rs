// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #374 (design: `tasks/doc/test-design/issue-374.md`) for ibis-formats: the reader by name (`ibis_formats::zip::Archive`) and the whole reading of a file
//! (`ibis_formats::open`, from telling its kind to its reader, then the save) refuse a broken zip with a reason or read it, and never panic.
use ibis_formats::{Kind, SaveOptions};

#[path = "../../ibis-ooxml/tests/zip_cases/mod.rs"]
mod zip_cases;
use zip_cases::{broken, two_entries, v19};

/// T04 (R4, R5) and T16 (V19): V01 to V16 and V19 by the reader by name: every name read; an error or the bytes, never a panic. V13 (overlapping entries) and V19 are refused when they are opened, as by `ibis_ooxml::zip`.
#[test]
fn t04_the_reader_by_name_refuses_or_reads_every_broken_zip() {
    let mut wrong = Vec::new();
    let mut all = broken(&two_entries());
    all.push(("V19".to_string(), v19(&two_entries())));
    for (name, z) in all {
        let r = std::panic::catch_unwind(|| {
            let Ok(archive) = ibis_formats::zip::Archive::new(&z) else { return true };
            for n in archive.names() {
                let _ = archive.read(&n);
                if let Ok(Some(mut reader)) = archive.open(&n) {
                    let _ = std::io::copy(&mut reader, &mut std::io::sink());
                }
            }
            false
        });
        match r {
            Err(_) => wrong.push(format!("{name}: a panic")),
            Ok(opened) if !opened && (name.starts_with("V13") || name == "V19") => wrong.push(format!("{name}: opened (refused by ibis_ooxml::zip)")),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

fn repo(path: &str) -> Vec<u8> {
    std::fs::read(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// T05 (R4): V01, V02, V05, V09 and V13 of a small good file of each kind ibis-formats reads by itself (docx, xlsx, pptx from the blank templates; docm and xlsb from test/editing),
/// through `ibis_formats::open` and, when it opens, the save in its own format: refused with a reason, or opened and saved; never a panic. (The OpenDocument kinds are read by ibis-odf,
/// which is above this crate.)
#[test]
fn t05_every_kind_refuses_or_saves_a_broken_zip() {
    let kinds: Vec<(&str, Vec<u8>)> = vec![
        ("docx", ibis_formats::blank_file(Kind::Document).unwrap()),
        ("xlsx", ibis_formats::blank_file(Kind::Workbook).unwrap()),
        ("pptx", ibis_formats::blank_file(Kind::Presentation).unwrap()),
        ("docm", repo("test/editing/docx-macro.docm")),
        ("xlsb", repo("test/editing/xlsb-sales.xlsb")),
    ];
    let wanted = ["V01", "V02", "V05", "V09", "V13"];
    let mut wrong = Vec::new();
    let mut tried = 0;
    for (kind, good) in &kinds {
        for (name, z) in broken(good).into_iter().filter(|(n, _)| wanted.iter().any(|w| n.starts_with(w)) || n.starts_with("V04")) {
            tried += 1;
            let r = std::panic::catch_unwind(|| match ibis_formats::open(z) {
                Err(e) => assert!(!e.to_string().is_empty(), "a reason"),
                Ok(opened) => {
                    let _ = opened.source.save(&opened.presentation, SaveOptions::default());
                }
            });
            if r.is_err() {
                wrong.push(format!("{kind} {name}: a panic"));
            }
        }
    }
    assert!(tried > 5 * 20, "every kind was broken ({tried})");
    assert!(wrong.is_empty(), "{wrong:#?}");
}
