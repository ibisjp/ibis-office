// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192): the face of a family the Mac draws a typeface name in is the one Word for Mac draws (Word 16.115.3's PDF of
//! `test/fixtures/k0192-mac-probe/G1-name-stand-ins.docx`, which has one paragraph for each typeface name of `G1-name-stand-ins-names.txt`).
//! - G12 "Helvetica Neue Medium" is drawn in HelveticaNeue-Medium (the face whose OS/2 weight class is 500), not HelveticaNeue (Regular): CoreText's weight
//!   trait of the Medium face (0.23) used to be mapped to 530, which the matching passed over for the 400 face.
//! - G35 "Avenir Book" is drawn in Avenir-Book, not Avenir-Roman: both are 400 and upright; the face CoreText gives for the family's name is Avenir-Book.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

/// The PDF ibisOffice writes for G1 (no window: `--export pdf`).
fn export() -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue400-mac-faces");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root.join("test/fixtures/k0192-mac-probe/G1-name-stand-ins.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let pdf = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "pdf")).expect("a PDF was written");
    std::fs::read(pdf).unwrap()
}

/// The typeface (the `BaseFont` without the subset's tag) of the first run of each line of page 1, from the top: one a paragraph of G1 (G00 first).
fn first_typeface_of_lines(pdf: &[u8]) -> Vec<String> {
    use ibis_pdf::cos::CosObj;
    let mut file = ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let entry = |file: &mut ibis_pdf::PdfContainer, dict: &ibis_pdf::cos::CosDict, key: &[u8]| file.deref(dict.get(key).unwrap_or(&CosObj::Null)).unwrap();
    let resources = entry(&mut file, &page, b"Resources").as_dict().cloned().unwrap();
    let fonts = entry(&mut file, &resources, b"Font").as_dict().cloned().unwrap();
    let CosObj::Stream { dict, data } = entry(&mut file, &page, b"Contents") else { panic!("the page is one stream") };
    let content = String::from_utf8_lossy(&file.decode_stream(&dict, &data).unwrap()).into_owned();
    // krilla writes each run as `BT ... /f0 10 Tf 1 0 0 -1 x y Tm [...]TJ ET`: the runs of one `y` are one line; its first run is the paragraph's text.
    let mut lines: Vec<(String, String)> = Vec::new();
    for run in content.split("BT ").skip(1) {
        let (font, rest) = run.split_once('/').unwrap().1.split_once(' ').unwrap();
        let y = rest.split(" Tm").next().unwrap().rsplit(' ').next().unwrap();
        let font = entry(&mut file, &fonts, font.as_bytes()).as_dict().cloned().unwrap();
        let Some(CosObj::Name(name)) = font.get(b"BaseFont") else { panic!("a font has a name") };
        let name = String::from_utf8_lossy(name).rsplit('+').next().unwrap().to_string();
        if lines.last().is_none_or(|(at, _)| at != y) {
            lines.push((y.to_string(), name));
        }
    }
    lines.into_iter().map(|(_, name)| name).collect()
}

/// G12 and G35 are drawn in the faces Word for Mac draws them in; G10 (Helvetica Neue) and G24 (CG Times, Times New Roman) stay as they were.
#[test]
fn issue400_g12_g35_the_face_of_the_name() {
    let have = |file: &str| Path::new("/System/Library/Fonts").join(file).exists();
    if !have("HelveticaNeue.ttc") || !have("Avenir.ttc") {
        eprintln!("this Mac lacks Helvetica Neue or Avenir: left out");
        return;
    }
    let lines = first_typeface_of_lines(&export());
    assert_eq!(lines.len(), 40, "a line for each of G00..G39: {lines:?}");
    assert_eq!(lines[12], "HelveticaNeue-Medium", "G12 Helvetica Neue Medium: {lines:?}");
    assert_eq!(lines[35], "Avenir-Book", "G35 Avenir Book: {lines:?}");
    assert_eq!(lines[10], "HelveticaNeue", "G10 Helvetica Neue: {lines:?}");
    assert_eq!(lines[24], "TimesNewRomanPSMT", "G24 CG Times: {lines:?}");
}
