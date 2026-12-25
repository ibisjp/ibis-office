// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400: a run in Symbol is drawn in macOS's Symbol.ttf where it has the character (Unicode's bullets and Greek), not in Helvetica. The font has no
//! Latin letter 'm', and GPUI skipped such a font, so the family was not found (the fork `forks/gpui-pre-macos`, `load_family`). Symbol's • is 0.46 em, as Windows'
//! symbol.ttf's that Word draws (Word's PDFs of the bench, e.g. clean__1edf67e1e5: SymbolMT); Helvetica's is 0.35 em.
//!
//! A character of Symbol's run that Symbol.ttf lacks is drawn as the other character of Adobe's table for the same glyph where Symbol.ttf has it: 0x6D is read as µ
//! U+00B5, Word's PDFs' text of it (ToUnicode of SymbolMT, the bench's clean__31665191de), and its glyph, Symbol's mu, is at μ U+03BC in Symbol.ttf; ∆ U+2206 and Ω U+2126 are
//! Δ U+0394 and Ω U+03A9 there.
//!
//! The document is `test/fixtures/issue400-symbol/symbol-runs.docx` (its `make.py`). macOS only: the font is macOS's.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// T1: the bullets of rows E and H are 0.46 em each at 11 pt (Symbol's advance), not Helvetica's 0.35 em.
#[test]
fn a_symbol_run_is_drawn_in_macos_symbol() {
    let pdf = export("t1");
    let mut container = PdfContainer::from_bytes(pdf).unwrap();
    let chars = interpret::interpret_page_scene(&mut container, 0).unwrap().text_index.chars;
    let bullets: Vec<f32> = chars.iter().filter(|c| c.ch == '•').map(|c| (c.rect_pt.x1 - c.rect_pt.x0).abs()).collect();
    assert_eq!(bullets.len(), 4, "the bullets of rows E and H");
    for w in &bullets {
        assert!((w - 0.46 * 11.0).abs() < 0.1, "a bullet {w:.2} pt wide, Symbol's 5.06: {bullets:?}");
    }
}

/// T2: the run in Symbol of rows E-H, M, D, O and P is drawn in Symbol (its `BaseFont`), and row N's no-break space keeps its line.
#[test]
fn a_symbol_character_is_drawn_as_the_same_glyph_symbol_has() {
    let lines = typefaces_of_lines(&export("t2"));
    assert_eq!(lines.len(), 9, "a line for each row: {lines:?}");
    for (row, faces) in ["E", "F", "G", "H", "M", "D", "O", "P"].iter().zip(&lines) {
        assert_eq!(faces.get(1).map(String::as_str), Some("Symbol"), "row {row}'s run in Symbol: {lines:?}");
    }
}

/// The PDF of the document, written in a folder of the test's own (`tag`).
/// The copied text of a character drawn as another's glyph is the document's (Word's PDF of the bench's clean__31665191de copies its U+F06D in Symbol as µ U+00B5).
/// Row M's µ (U+F06D, read as the table's first character) is drawn with the glyph of row F's μ; row D's ∆ with the glyph of row P's Δ. One glyph has one ToUnicode (the
/// character it was first drawn for: μ of row F, ∆ of row D), and the other character drawn with it is the text of an `ActualText` span (the PDF writer's), which a copy finds.
#[test]
fn a_symbol_character_drawn_as_another_is_copied_as_itself() {
    let pdf = export("t3");
    let actual: Vec<String> = page_content(&pdf).split("/ActualText<FEFF").skip(1).map(|t| t.split('>').next().unwrap().to_string()).collect();
    assert_eq!(actual, ["00B5", "0394"], "row M's µ and row P's Δ");
    let mut container = PdfContainer::from_bytes(pdf).unwrap();
    let chars = interpret::interpret_page_scene(&mut container, 0).unwrap().text_index.chars;
    let count = |ch: char| chars.iter().filter(|c| c.ch == ch).count();
    // The glyphs' own characters (ToUnicode): μ and ∆ twice each, row O's Ω U+2126 once and no U+03A9.
    let copied: Vec<(char, usize)> = ['\u{3bc}', '\u{2206}', '\u{2126}', '\u{3a9}'].iter().map(|&ch| (ch, count(ch))).collect();
    assert_eq!(copied, [('\u{3bc}', 2), ('\u{2206}', 2), ('\u{2126}', 1), ('\u{3a9}', 0)]);
}

/// The page's content stream, as text.
fn page_content(pdf: &[u8]) -> String {
    use ibis_pdf::cos::CosObj;
    let mut file = PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let contents = file.deref(page.get(b"Contents").unwrap_or(&CosObj::Null)).unwrap();
    let CosObj::Stream { dict, data } = contents else { panic!("the page is one stream") };
    String::from_utf8_lossy(&file.decode_stream(&dict, &data).unwrap()).into_owned()
}

fn export(tag: &str) -> Vec<u8> {
    let dir = root().join("target").join("issue400-mac-symbol-face").join(tag);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(root().join("test/fixtures/issue400-symbol/symbol-runs.docx"))
        .output()
        .expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    std::fs::read(dir.join("symbol-runs.pdf")).unwrap()
}

/// The typefaces (`BaseFont` without the subset's tag) of the runs of each line of page 1, from the top, in the order they are written.
fn typefaces_of_lines(pdf: &[u8]) -> Vec<Vec<String>> {
    use ibis_pdf::cos::CosObj;
    let mut file = PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let entry = |file: &mut PdfContainer, dict: &ibis_pdf::cos::CosDict, key: &[u8]| file.deref(dict.get(key).unwrap_or(&CosObj::Null)).unwrap();
    let resources = entry(&mut file, &page, b"Resources").as_dict().cloned().unwrap();
    let fonts = entry(&mut file, &resources, b"Font").as_dict().cloned().unwrap();
    let CosObj::Stream { dict, data } = entry(&mut file, &page, b"Contents") else { panic!("the page is one stream") };
    let content = String::from_utf8_lossy(&file.decode_stream(&dict, &data).unwrap()).into_owned();
    // krilla writes each run as `BT ... /f0 10 Tf 1 0 0 -1 x y Tm [...]TJ ET`: the runs of one `y` are one line.
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    // A run is `BT [/Span<<…>>BDC ]0 Tr/fN size Tf 1 0 0 -1 x y Tm…`.
    for run in content.split("BT").skip(1) {
        let (font, rest) = run.split_once("Tr/").unwrap().1.split_once(' ').unwrap();
        let y = rest.split(" Tm").next().unwrap().rsplit(' ').next().unwrap().to_string();
        let font = entry(&mut file, &fonts, font.as_bytes()).as_dict().cloned().unwrap();
        let Some(CosObj::Name(name)) = font.get(b"BaseFont") else { panic!("a font has a name") };
        let name = String::from_utf8_lossy(name).rsplit('+').next().unwrap().to_string();
        match lines.last_mut() {
            Some((at, faces)) if *at == y => faces.push(name),
            _ => lines.push((y, vec![name])),
        }
    }
    lines.into_iter().map(|(_, faces)| faces).collect()
}
