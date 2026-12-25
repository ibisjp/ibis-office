// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400, the Mac lane's item 3 (D): a typeface name with a weight in it that is a face's own name on the Mac is drawn in that face.
//!
//! The Mac's text system picks a family's face by the weight CoreText gives it, which is not always the file's `OS/2` `usWeightClass`: Hiragino Sans W3's is 300
//! where CoreText's is 400 (W2's 300), so "Hiragino Sans W3" asked for at 300 drew W2, 2–3% narrow (TD01, TD07).
//! The document is `test/fixtures/issue400-d/weight-names.docx` (`scripts/gen-issue400-d-weight-names-fixture.py`): one paragraph a name, in that name for every slot.
//! An integration test written with the CLI (`--export pdf`): the library's tests do not run on the main thread, where GPUI's Mac platform must be made.
#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

/// Each paragraph's name (the generator's `NAMES`) and the face that has it as its own name on macOS (its PostScript name).
const FACES: [(&str, &str); 8] = [
    ("Hiragino Sans W3", "HiraginoSans-W3"),
    ("Hiragino Sans W2", "HiraginoSans-W2"),
    ("Hiragino Sans W6", "HiraginoSans-W6"),
    ("Hiragino Mincho ProN W3", "HiraMinProN-W3"),
    ("Helvetica Neue Light", "HelveticaNeue-Light"),
    ("Helvetica Neue UltraLight", "HelveticaNeue-UltraLight"),
    ("Helvetica Neue Medium", "HelveticaNeue-Medium"),
    ("Avenir Next Demi Bold", "AvenirNext-DemiBold"),
];

/// The PDF ibisOffice writes for the document (no window: `--export pdf`).
fn export() -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue400-mac-d-weight-names");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root.join("test/fixtures/issue400-d/weight-names.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let pdf = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "pdf")).expect("a PDF was written");
    std::fs::read(pdf).unwrap()
}

/// The typeface (the `BaseFont` without the subset's tag) of the first run of each line of page 1, from the top.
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
    // krilla writes each run as `BT ... /f0 10 Tf 1 0 0 -1 x y Tm [...]TJ ET`: the runs of one `y` are one line.
    let mut lines: Vec<(String, String)> = Vec::new();
    for run in content.split("BT ").skip(1) {
        let (font, rest) = run.split_once('/').unwrap().1.split_once(' ').unwrap();
        let y = rest.split(" Tm").next().unwrap().rsplit(' ').next().unwrap();
        let font = entry(&mut file, &fonts, font.as_bytes()).as_dict().cloned().unwrap();
        let Some(CosObj::Name(name)) = font.get(b"BaseFont") else { panic!("a font has a name") };
        // (A CID font's name ends in its encoding: HiraginoSans-W3-Identity-H.)
        let name = String::from_utf8_lossy(name).rsplit('+').next().unwrap().trim_end_matches("-Identity-H").to_string();
        if lines.last().is_none_or(|(at, _)| at != y) {
            lines.push((y.to_string(), name));
        }
    }
    lines.into_iter().map(|(_, name)| name).collect()
}

/// TD32: each name is drawn in the face whose own name it is (Hiragino Sans W3 in W3, not W2).
#[test]
fn td32_a_name_with_a_weight_is_its_own_face() {
    let have = |file: &str| Path::new("/System/Library/Fonts").join(file).exists();
    for file in ["ヒラギノ角ゴシック W3.ttc", "ヒラギノ角ゴシック W2.ttc", "ヒラギノ角ゴシック W6.ttc", "ヒラギノ明朝 ProN.ttc", "HelveticaNeue.ttc", "Avenir Next.ttc"] {
        if !have(file) {
            eprintln!("this Mac lacks {file}: left out");
            return;
        }
    }
    let lines = first_typeface_of_lines(&export());
    assert_eq!(lines.len(), FACES.len(), "a line for each name: {lines:?}");
    let wrong: Vec<String> = FACES
        .iter()
        .zip(&lines)
        .filter(|((_, want), got)| want != got)
        .map(|((name, want), got)| format!("{name}: {got}, not {want}"))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
