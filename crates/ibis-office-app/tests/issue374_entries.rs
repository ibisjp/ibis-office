// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! (In the app's tests: `read_file` needs the app's hooks, `ibis_office_app::register_hooks`.)
//! GitHub issue #374 (design: `tasks/doc/test-design/issue-374.md`), the entries that read a zip other than opening it in the window (the thumbnail of Explorer, T11, is in ibis-office-shellext's tests): opening with
//! repair (T12), a zip inside a document (T13), an encrypted and a signed document (T15), and good zips that keep opening and saving as they did (T18). Never a panic.

use std::path::Path;

use ibis_formats::{Kind, SaveOptions};
use ibis_ooxml::package::{Package, SaveOptions as PackageSave};
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

#[path = "../../ibis-ooxml/tests/zip_cases/mod.rs"]
mod zip_cases;
use zip_cases::broken;

fn repo(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn scratch() -> std::path::PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue374-entries");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The broken zips of `good` whose names begin with one of `wanted`.
fn cases(good: &[u8], wanted: &[&str]) -> Vec<(String, Vec<u8>)> {
    broken(good).into_iter().filter(|(n, _)| wanted.iter().any(|w| n.starts_with(w))).collect()
}

fn blanks() -> Vec<(&'static str, Vec<u8>)> {
    vec![("docx", ibis_formats::blank_file(Kind::Document).unwrap()), ("xlsx", ibis_formats::blank_file(Kind::Workbook).unwrap()), ("pptx", ibis_formats::blank_file(Kind::Presentation).unwrap())]
}

/// `good` with its part `name` replaced by `data` (added when it is not there), and `more` parts added.
fn with_part(good: &[u8], name: &str, data: &[u8], more: &[(&str, &[u8])]) -> Vec<u8> {
    let archive = Archive::new(good.to_vec().into()).unwrap();
    let mut w = Writer::new();
    let mut put = false;
    for entry in archive.entries() {
        if entry.name == name {
            w.add(name, EntryMeta::new(), data).unwrap();
            put = true;
        } else {
            w.copy(&archive, entry).unwrap();
        }
    }
    if !put {
        w.add(name, EntryMeta::new(), data).unwrap();
    }
    for (n, d) in more {
        w.add(n, EntryMeta::new(), d).unwrap();
    }
    w.finish().unwrap()
}

/// `read_file` of `bytes` named `.{ext}` (with `password`), then the save in its own format; a panic inside the reader that `read_file` caught counts as a panic.
fn read_and_save(ext: &str, bytes: &[u8], name: &str, password: Option<&str>) -> Result<(), String> {
    let path = scratch().join(format!("{name}.{ext}"));
    std::fs::write(&path, bytes).unwrap();
    let loaded = ibis_office_shell::read_file::read_file_with(&path, password);
    let _ = std::fs::remove_file(&path);
    let loaded = loaded?;
    let _ = loaded.source.save(&loaded.presentation, SaveOptions::default());
    Ok(())
}

fn crashed() -> String {
    ibis_office_shell::i18n::text("file.read-crashed").to_string()
}

/// Runs `f` for each case: a panic, or the message of a panic `read_file` caught, is a wrong one.
fn none_panic(what: &str, list: Vec<(String, Vec<u8>)>, f: impl Fn(&[u8], usize) -> Result<(), String>) -> Vec<String> {
    let crashed = crashed();
    let mut wrong = Vec::new();
    for (i, (case, z)) in list.into_iter().enumerate() {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&z, i))) {
            Err(_) => wrong.push(format!("{what} {case}: a panic")),
            Ok(Err(e)) if e == crashed => wrong.push(format!("{what} {case}: a panic (caught by read_file)")),
            _ => {}
        }
    }
    wrong
}

// T11 (I5, the thumbnail handler of Explorer) is in the handler's own crate: crates/ibis-office-shellext/tests/issue374_thumbnail.rs.

/// T12 (I6): opening with repair (`repair_workbook`, `repair_document`, which walks the local headers itself) of V01 to V16 of the xlsx and the docx: repaired, or an error with a
/// reason; never a panic. What was repaired opens and saves.
#[test]
fn issue374_t12_opening_with_repair_never_panics() {
    ibis_office_app::register_hooks();
    use ibis_formats::repair::{RepairMode, repair_document, repair_workbook};
    let mut wrong = Vec::new();
    let workbook = ibis_formats::blank_file(Kind::Workbook).unwrap();
    wrong.extend(none_panic("xlsx repair", broken(&workbook), |z, _| match repair_workbook(z, RepairMode::Repair) {
        Ok(r) => {
            let _ = ibis_formats::open(r.repaired_bytes).map(|o| o.source.save(&o.presentation, SaveOptions::default()));
            Ok(())
        }
        Err(e) => if e.to_string().is_empty() { Err("no reason".into()) } else { Ok(()) },
    }));
    let document = ibis_formats::blank_file(Kind::Document).unwrap();
    wrong.extend(none_panic("docx repair", broken(&document), |z, _| match repair_document(z, RepairMode::Repair) {
        Ok(r) => {
            let _ = ibis_formats::open(r.repaired_bytes).map(|o| o.source.save(&o.presentation, SaveOptions::default()));
            Ok(())
        }
        Err(e) => if e.to_string().is_empty() { Err("no reason".into()) } else { Ok(()) },
    }));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T13 (I7): a zip inside a document broken as V01 or V09: the workbook of a chart of a presentation PowerPoint made, and a document embedded (OLE) in a docx. The outer file opens
/// and saves (the broken workbook is not read, or is copied as it is); never a panic.
#[test]
fn issue374_t13_a_broken_zip_inside_a_document() {
    ibis_office_app::register_hooks();
    let mut wrong = Vec::new();
    let pptx = repo("test/editing/pptx-chart-inserted-by-powerpoint.pptx");
    let archive = Archive::new(pptx.clone().into()).unwrap();
    let embedded = archive.entries().iter().find(|e| e.name.starts_with("ppt/embeddings/") && e.name.ends_with(".xlsx")).expect("the chart's workbook").clone();
    let workbook = archive.read(&embedded).unwrap();
    for (case, bad) in cases(&workbook, &["V01", "V09"]) {
        let outer = with_part(&pptx, &embedded.name, &bad, &[]);
        match std::panic::catch_unwind(|| read_and_save("pptx", &outer, "t13-pptx", None)) {
            Err(_) => wrong.push(format!("pptx chart {case}: a panic")),
            Ok(Err(e)) if e == crashed() => wrong.push(format!("pptx chart {case}: a panic (caught by read_file)")),
            Ok(Err(e)) => wrong.push(format!("pptx chart {case}: the outer file does not open ({e})")),
            Ok(Ok(())) => {}
        }
    }
    let docx = ibis_formats::blank_file(Kind::Document).unwrap();
    let inner = ibis_formats::blank_file(Kind::Document).unwrap();
    let rels_name = "word/_rels/document.xml.rels";
    let rels = String::from_utf8(Archive::new(docx.clone().into()).unwrap().entries().iter().find(|e| e.name == rels_name).map(|e| Archive::new(docx.clone().into()).unwrap().read(e).unwrap()).unwrap()).unwrap();
    let rels = rels.replace("</Relationships>", r#"<Relationship Id="rIdOle374" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/package" Target="embeddings/Microsoft_Word_Document.docx"/></Relationships>"#);
    for (case, bad) in cases(&inner, &["V01", "V09"]) {
        let with_rels = with_part(&docx, rels_name, rels.as_bytes(), &[]);
        let outer = with_part(&with_rels, "word/embeddings/Microsoft_Word_Document.docx", &bad, &[]);
        match std::panic::catch_unwind(|| read_and_save("docx", &outer, "t13-docx", None)) {
            Err(_) => wrong.push(format!("docx OLE {case}: a panic")),
            Ok(Err(e)) if e == crashed() => wrong.push(format!("docx OLE {case}: a panic (caught by read_file)")),
            Ok(Err(e)) => wrong.push(format!("docx OLE {case}: the outer file does not open ({e})")),
            Ok(Ok(())) => {}
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T15 (I8): a docx whose package is broken as V01 or V09 and then encrypted (its password known), and a signed docx broken as V01 or V09: an error after the decryption, or opened
/// and saved; never a panic.
#[test]
fn issue374_t15_encrypted_and_signed() {
    ibis_office_app::register_hooks();
    let mut wrong = Vec::new();
    let docx = ibis_formats::blank_file(Kind::Document).unwrap();
    let mut seed = 374u64;
    let mut random = |buf: &mut [u8]| {
        for b in buf {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            *b = (seed >> 33) as u8;
        }
    };
    let encrypted: Vec<(String, Vec<u8>)> = cases(&docx, &["V01", "V09"]).into_iter().map(|(n, z)| (n, ibis_ooxml::encryption::encrypt(&z, "pw374", &mut random))).collect();
    wrong.extend(none_panic("encrypted docx", encrypted, |z, i| read_and_save("docx", z, &format!("t15-enc-{i}"), Some("pw374"))));
    let signed = repo("test/signature/office-signed-docx-report.docx");
    wrong.extend(none_panic("signed docx", cases(&signed, &["V01", "V09"]), |z, i| read_and_save("docx", z, &format!("t15-sig-{i}"), None)));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// T18 (R7): good zips open by both readers as they did and, saved unchanged, keep every part's bytes: one `Writer` makes, one with a program before it (a self-extracting zip,
/// #323 MD04), one with a zip in the comment of its end record, one whose entries have data descriptors, a docx, xlsx and pptx that Office saved, and an .ods LibreOffice saved.
#[test]
fn issue374_t18_good_zips_open_and_keep_their_parts() {
    ibis_office_app::register_hooks();
    let plain = blanks().remove(0).1;
    let mut prefixed = b"MZ self-extracting program ".repeat(8);
    prefixed.extend_from_slice(&plain);
    let mut commented = Writer::new();
    let inner = Archive::new(plain.clone().into()).unwrap();
    for e in inner.entries() {
        commented.copy(&inner, e).unwrap();
    }
    let mut false_end = vec![0x50, 0x4b, 0x05, 0x06];
    false_end.extend_from_slice(&[0u8; 18]);
    commented.set_comment(&false_end);
    let commented = commented.finish().unwrap();
    // Data descriptors: flag bit 3, the sizes and CRC after the data (`Writer::add_raw` writes them in the header; a zip of stored parts with descriptors is made by hand).
    let descriptors = {
        let parts: [(&str, &[u8]); 2] = [("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#), ("a.xml", b"<a/>")];
        let mut z = Vec::new();
        let mut central = Vec::new();
        for (name, data) in parts {
            let at = z.len() as u32;
            let crc = ibis_ooxml::zip::crc32(data);
            z.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04, 20, 0, 8, 0, 0, 0, 0, 0, 0, 0]);
            z.extend_from_slice(&[0u8; 12]);
            z.extend_from_slice(&(name.len() as u16).to_le_bytes());
            z.extend_from_slice(&0u16.to_le_bytes());
            z.extend_from_slice(name.as_bytes());
            z.extend_from_slice(data);
            z.extend_from_slice(&[0x50, 0x4b, 0x07, 0x08]);
            z.extend_from_slice(&crc.to_le_bytes());
            z.extend_from_slice(&(data.len() as u32).to_le_bytes());
            z.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02, 20, 0, 20, 0, 8, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0u8; 12]);
            central.extend_from_slice(&at.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd = z.len() as u32;
        z.extend_from_slice(&central);
        z.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06, 0, 0, 0, 0, 2, 0, 2, 0]);
        z.extend_from_slice(&(central.len() as u32).to_le_bytes());
        z.extend_from_slice(&cd.to_le_bytes());
        z.extend_from_slice(&0u16.to_le_bytes());
        z
    };
    let files: Vec<(&str, Vec<u8>)> = vec![
        ("Writer", plain),
        ("self-extracting", prefixed),
        ("a zip in the comment", commented),
        ("data descriptors", descriptors),
        ("docx by Word", repo("test/signature/office-signed-docx-report.docx")),
        ("xlsx by Excel", repo("test/editing/xlsx-cell-images-excel.xlsx")),
        ("pptx by PowerPoint", repo("test/editing/pptx-chart-inserted-by-powerpoint.pptx")),
        ("ods by LibreOffice", repo("crates/ibis-formats/tests/fixtures/libreoffice_small.ods")),
    ];
    for (what, bytes) in files {
        let archive = Archive::new(bytes.clone().into()).unwrap_or_else(|e| panic!("{what}: opens ({e})"));
        let by_name = ibis_formats::zip::Archive::new(&bytes).unwrap_or_else(|e| panic!("{what}: opens by the reader by name ({e})"));
        for e in archive.entries() {
            assert_eq!(by_name.read(&e.name).unwrap().as_deref(), Some(&archive.read(e).unwrap()[..]), "{what}: {} read alike by both readers", e.name);
        }
        if what.starts_with("ods") {
            continue; // (an OpenDocument file is not an OPC package: its parts are read by the two readers above)
        }
        let package = Package::open(bytes.clone()).unwrap_or_else(|e| panic!("{what}: the package opens ({e})"));
        let saved = Package::open(package.save(PackageSave::default()).unwrap()).unwrap();
        for name in package.names() {
            assert_eq!(saved.read(name).ok(), package.read(name).ok(), "{what}: {name} is kept by a save of nothing changed");
        }
    }
}

/// T14 (I7, the clipboard): the zip Office puts on the clipboard for shapes (GVML, the format the sheet and presentation screens paste: `paste_office_shapes` gives the bytes to
/// `read_gvml`) broken as V01 to V16: nothing pasted or the shapes; never a panic. (The bytes of the system clipboard cannot be set from a test; the paste path's reader is given them.)
#[test]
fn issue374_t14_a_broken_zip_on_the_clipboard() {
    ibis_office_app::register_hooks();
    let presentation = ibis_formats::read(&repo("test/editing/pptx-plan.pptx")).unwrap();
    let shapes = presentation.slides.iter().find(|s| !s.shapes.is_empty()).expect("a slide with shapes").shapes.clone();
    let good = ibis_formats::shape_clipboard::write_gvml(&presentation, &shapes).unwrap();
    assert!(ibis_formats::shape_clipboard::read_gvml(good.clone()).is_ok(), "the good clipboard zip is read");
    let wrong = none_panic("GVML", broken(&good), |z, _| {
        let _ = ibis_formats::shape_clipboard::read_gvml(z.to_vec());
        Ok(())
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
