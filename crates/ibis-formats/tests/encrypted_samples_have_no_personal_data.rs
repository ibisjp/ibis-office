// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The rule of the test files: the protected samples in `test/editing/` (`enc-*`, `docx-encrypted.docx`, `xlsx-encrypted.xlsx`; password `ibis123`) hold no name of a person or a PC, neither in the
//! file as it is (the summary information of the old formats is not encrypted) nor in what it holds once decrypted (`docProps/core.xml`, `docProps/app.xml`): `dc:creator`, `cp:lastModifiedBy`,
//! `Company` and `Manager` are empty. The names are looked for as UTF-8, UTF-16 and Shift_JIS.

const FILES: [&str; 8] = ["docx-encrypted.docx", "xlsx-encrypted.xlsx", "enc-word.docm", "enc-excel.xlsm", "enc-ppt.pptx", "enc-excel97.xls", "enc-ppt97.ppt", "enc-word97.doc"];

/// The words to look for: the names of the person and the PC that make the files, never written in this source. They are read from `git config user.name` and `user.email` (the parts of the name and the
/// address), the PC's name and the user's name of the environment, and the lines of `work/commander/personal-words.txt` (not committed; a file that is not there is left out).
fn words() -> Vec<String> {
    let git = |key: &str| std::process::Command::new("git").args(["config", key]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let mut words: Vec<String> = Vec::new();
    for value in [git("user.name"), git("user.email"), std::env::var("COMPUTERNAME").unwrap_or_default(), std::env::var("USERNAME").unwrap_or_default()] {
        words.push(value.clone());
        words.extend(value.split(|c: char| c.is_whitespace() || c == '@').map(str::to_string));
    }
    let list = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../work/commander/personal-words.txt");
    if let Ok(text) = std::fs::read_to_string(list) {
        words.extend(text.lines().map(|l| l.trim().to_string()));
    }
    words.retain(|w| w.chars().count() >= 3);
    words.sort();
    words.dedup();
    words
}

fn patterns() -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    for word in words() {
        for variant in [word.clone(), word.to_lowercase(), word.to_uppercase()] {
            out.push(variant.as_bytes().to_vec());
            out.push(variant.encode_utf16().flat_map(|u| u.to_le_bytes()).collect());
            out.push(variant.encode_utf16().flat_map(|u| u.to_be_bytes()).collect());
            if let (bytes, _, false) = encoding_rs::SHIFT_JIS.encode(&variant) {
                out.push(bytes.into_owned());
            }
        }
    }
    out
}

fn found(bytes: &[u8], patterns: &[Vec<u8>]) -> Option<String> {
    patterns.iter().find(|p| !p.is_empty() && bytes.windows(p.len()).any(|w| w == p.as_slice())).map(|p| format!("{p:02x?}"))
}

#[test]
fn the_protected_samples_name_nobody() {
    if !fixtures_present() { return; }
    let mut wrong: Vec<String> = Vec::new();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let patterns = patterns();
    for name in FILES {
        let data = std::fs::read(root.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        if let Some(p) = found(&data, &patterns) { wrong.push(format!("{name}: a name in the file as it is {p}")); }
        let plain = ibis_formats::decrypt(&data, "ibis123").unwrap_or_else(|e| panic!("{name}: {e}"));
        let package = ibis_ooxml::Package::open(plain).unwrap_or_else(|e| panic!("{name}: {e}"));
        for part in package.names().map(str::to_string).collect::<Vec<_>>() {
            let bytes = package.read(&part).unwrap();
            if let Some(p) = found(&bytes, &patterns) { wrong.push(format!("{name}: a name in {part} {p}")); }
        }
        for (part, tags) in [("docProps/core.xml", &["dc:creator", "cp:lastModifiedBy"][..]), ("docProps/app.xml", &["Company", "Manager"][..])] {
            let Ok(bytes) = package.read(part) else { continue };
            let xml = String::from_utf8_lossy(&bytes).to_string();
            for tag in tags {
                if let Some(at) = xml.find(&format!("<{tag}>")) {
                    let rest = &xml[at + tag.len() + 2..];
                    if !rest.starts_with(&format!("</{tag}>")) { wrong.push(format!("{name}: {part} {tag} is not empty: {}", &rest[..rest.len().min(40)])); }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// How the samples are cleaned when Office has put a name in them: `cargo test --release -p ibis-formats --test encrypted_samples_have_no_personal_data -- --ignored scrub`. Decrypts the OOXML
/// ones, empties `dc:creator`, `cp:lastModifiedBy`, `Company` and `Manager`, takes out the `absPath` (the path the file was saved at) of a workbook, and encrypts again with the same password.
#[test]
#[ignore = "rewrites the samples"]
fn scrub_the_samples() {
    if !fixtures_present() { return; }
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing");
    let empty = |xml: &str, tag: &str| -> String {
        let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
        match (xml.find(&open), xml.find(&close)) {
            (Some(a), Some(b)) if a + open.len() <= b => format!("{}{}", &xml[..a + open.len()], &xml[b..]),
            _ => xml.to_string(),
        }
    };
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut random = |bytes: &mut [u8]| {
        for b in bytes {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *b = (seed >> 24) as u8;
        }
    };
    for name in ["enc-word.docm", "enc-excel.xlsm", "enc-ppt.pptx"] {
        let data = std::fs::read(root.join(name)).unwrap();
        let mut package = ibis_ooxml::Package::open(ibis_formats::decrypt(&data, "ibis123").unwrap()).unwrap();
        for (part, tags) in [("docProps/core.xml", &["dc:creator", "cp:lastModifiedBy"][..]), ("docProps/app.xml", &["Company", "Manager"][..])] {
            if let Ok(bytes) = package.read(part) {
                let mut xml = String::from_utf8(bytes).unwrap();
                for tag in tags {
                    xml = empty(&xml, tag);
                }
                package.set_bytes(part, xml.into_bytes());
            }
        }
        if let Ok(bytes) = package.read("xl/workbook.xml") {
            let xml = String::from_utf8(bytes).unwrap();
            let cleaned = match (xml.find("<mc:AlternateContent"), xml.find("</mc:AlternateContent>")) {
                (Some(a), Some(b)) if xml[a..b].contains("absPath") => format!("{}{}", &xml[..a], &xml[b + "</mc:AlternateContent>".len()..]),
                _ => xml,
            };
            package.set_bytes("xl/workbook.xml", cleaned.into_bytes());
        }
        let plain = package.save(ibis_ooxml::SaveOptions::default()).unwrap();
        std::fs::write(root.join(name), ibis_ooxml::encryption::encrypt(&plain, "ibis123", &mut random)).unwrap();
    }
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
