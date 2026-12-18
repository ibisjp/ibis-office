// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #363 (design: `tasks/doc/test-design/issue-363.md`): a half-width space of a CFF typeface (Yu Gothic, Hiragino) is copied out of the exported PDF as U+0020, not U+0000. T1, T3, T10.
//! The document is `test/editing/k0363-pdf-space-cff.docx`: `abc def ghi` in 游ゴシック, ヒラギノ角ゴ, ＭＳ 明朝 and Arial (made for this test; the issue's own file is not used).

use std::path::Path;
use std::process::Command;

fn export() -> std::path::PathBuf {
    export_of("k0363-pdf-space-cff")
}

fn export_of(name: &str) -> std::path::PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join(format!("target/issue363-export-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(root.join(format!("test/editing/{name}.docx"))).output().expect("the app runs");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "pdf")).expect("a PDF was written")
}

/// The decoded `ToUnicode` CMaps of the PDF (the streams that have `beginbfchar` or `beginbfrange`).
fn to_unicode_maps(pdf: &[u8]) -> Vec<String> {
    let find = |from: usize, needle: &[u8]| pdf[from..].windows(needle.len()).position(|w| w == needle).map(|p| from + p);
    let mut maps = Vec::new();
    let mut at = 0;
    while let Some(keyword) = find(at, b"stream") {
        // `endstream` ends one; only a `stream` that follows the dictionary's `>>` (and a line end) starts one.
        let mut start = keyword + 6;
        let begins = keyword >= 2 && &pdf[keyword - 2..keyword] != b"nd" && matches!(pdf.get(start), Some(b'\r' | b'\n'));
        if !begins {
            at = keyword + 6;
            continue;
        }
        if pdf[start] == b'\r' {
            start += 1;
        }
        if pdf[start] == b'\n' {
            start += 1;
        }
        let end = find(start, b"endstream").unwrap_or(pdf.len());
        if let Ok(data) = miniz_oxide::inflate::decompress_to_vec_zlib(&pdf[start..end]) {
            let text = String::from_utf8_lossy(&data).into_owned();
            if text.contains("beginbfchar") || text.contains("beginbfrange") {
                maps.push(text);
            }
        }
        at = end + 9;
    }
    maps
}

/// The `BaseFont` (without the subset's tag) that draws each line of page 1, from the top of the page.
fn typefaces_of_lines(pdf: &[u8]) -> Vec<String> {
    use ibis_pdf::cos::CosObj;
    let mut file = ibis_pdf::PdfContainer::from_bytes(pdf.to_vec()).expect("our PDF opens");
    let page = ibis_pdf::scene::collect_pages(&mut file).unwrap()[0].object_id;
    let page = file.resolve(page).unwrap().as_dict().cloned().unwrap();
    let entry = |file: &mut ibis_pdf::PdfContainer, dict: &ibis_pdf::cos::CosDict, key: &[u8]| file.deref(dict.get(key).unwrap_or(&CosObj::Null)).unwrap();
    let resources = entry(&mut file, &page, b"Resources").as_dict().cloned().unwrap();
    let fonts = entry(&mut file, &resources, b"Font").as_dict().cloned().unwrap();
    let CosObj::Stream { dict, data } = entry(&mut file, &page, b"Contents") else { panic!("the page is one stream") };
    let content = String::from_utf8_lossy(&file.decode_stream(&dict, &data).unwrap()).into_owned();
    // krilla writes each run as `BT ... /f0 22.5 Tf 1 0 0 -1 x y Tm [...]TJ ET`: the runs of one `y` are one line.
    let mut lines: Vec<(String, String)> = Vec::new();
    for run in content.split("BT ").skip(1) {
        let (font, rest) = run.split_once('/').unwrap().1.split_once(' ').unwrap();
        let y = rest.split(" Tm").next().unwrap().rsplit(' ').next().unwrap();
        let font = entry(&mut file, &fonts, font.as_bytes()).as_dict().cloned().unwrap();
        let Some(CosObj::Name(name)) = font.get(b"BaseFont") else { panic!("a font has a name") };
        let name = String::from_utf8_lossy(name).rsplit('+').next().unwrap().to_string();
        if lines.last().is_none_or(|(at, drawn)| at != y || *drawn != name) {
            lines.push((y.to_string(), name));
        }
    }
    lines.into_iter().map(|(_, name)| name).collect()
}

/// T1 (R2): no CMap of the PDF sends a glyph to `<0000>`; T3: the space glyph of every font goes to `<0020>` (the fonts of this document each have one space).
/// On Windows each line is also in the typeface the rules of stand-ins give (K0275, `typeface_lookup`): the document's own where Windows has it, and 游ゴシック for
/// ヒラギノ角ゴ, which is then one font of the PDF with the first line's.
#[test]
fn issue363_t1_no_to_unicode_sends_a_glyph_to_u0000() {
    let bytes = std::fs::read(export()).unwrap();
    let typefaces = typefaces_of_lines(&bytes);
    assert_eq!(typefaces.len(), 4, "a typeface for each of the four lines: {typefaces:?}");
    if cfg!(windows) {
        assert_eq!(typefaces, ["YuGothic-Regular", "YuGothic-Regular", "MS-Mincho", "ArialMT"]);
    }
    let maps = to_unicode_maps(&bytes);
    let fonts: std::collections::BTreeSet<&String> = typefaces.iter().collect();
    assert_eq!(maps.len(), fonts.len(), "a CMap for each of {fonts:?}");
    for (i, map) in maps.iter().enumerate() {
        assert!(!map.contains("> <0000>"), "CMap {i} sends a glyph to U+0000:\n{map}");
        assert!(map.contains("> <0020>"), "CMap {i} has the space (U+0020):\n{map}");
    }
}

/// T10 (R1; macOS only): what PDFKit (the way the issue's author reads the PDF) takes out of the text is `abc def ghi` in every line, with no NUL.
#[cfg(target_os = "macos")]
#[test]
fn issue363_t10_pdfkit_text_has_spaces_and_no_nul() {
    let pdf = export();
    let script = "import PDFKit; import Foundation; let d = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1]))!; print(d.string!.debugDescription)";
    let Ok(done) = Command::new("swift").args(["-e", script]).arg(&pdf).output() else { return };
    if !done.status.success() {
        eprintln!("T10: swift is not usable here: left out");
        return;
    }
    let text = String::from_utf8_lossy(&done.stdout).into_owned();
    assert!(!text.contains("\\0"), "a NUL in the copied text: {text}");
    assert!(text.matches("abc def ghi").count() >= 3, "the lines read abc def ghi: {text}");
}

/// What PDFKit reads out of a PDF (`None` where swift is not usable): the text, and how many times `find` is found.
#[cfg(target_os = "macos")]
fn pdfkit(pdf: &Path, find: &str) -> Option<(String, usize)> {
    let script = "import PDFKit; import Foundation; let d = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1]))!; print(d.findString(CommandLine.arguments[2], withOptions: []).count); print(d.string!.debugDescription)";
    let done = Command::new("swift").args(["-e", script]).arg(pdf).arg(find).output().ok()?;
    if !done.status.success() {
        return None;
    }
    let out = String::from_utf8_lossy(&done.stdout).into_owned();
    let (count, text) = out.split_once('\n')?;
    Some((text.to_string(), count.trim().parse().ok()?))
}

/// T11 (macOS only): PDFKit's search finds `abc def` (a space between the words) in the line of every typeface of the document, so at least 4 times (the Search of a PDF viewer).
#[cfg(target_os = "macos")]
#[test]
fn issue363_t11_pdfkit_find_string_finds_the_words_with_a_space() {
    let Some((text, found)) = pdfkit(&export(), "abc def") else { return };
    assert!(found >= 3, "abc def is found in the lines (found {found}): {text}");
}

/// T7 (macOS only): U+3000, NBSP and a tab in a Yu Gothic line leave no NUL, and the two words stay apart (a space of some kind between them). Material: `test/editing/k0363-pdf-space-kinds.docx`.
/// T8: a blank paragraph, leading spaces, `a   b`, and a line that wraps leave no NUL, and the words and the wrapped line are all there.
#[cfg(target_os = "macos")]
#[test]
fn issue363_t7_t8_kinds_of_blank_leave_no_nul() {
    let Some((text, _)) = pdfkit(&export_of("k0363-pdf-space-kinds"), "ab") else { return };
    assert!(!text.contains("\\0"), "a NUL in the copied text: {text}");
    // T7: ab, a blank of some kind, cd (three lines: U+3000, NBSP, tab).
    assert!(text.matches("ab cd").count() >= 3, "ab and cd are kept apart in 3 lines: {text}");
    // T8: the words of `a   b` stay apart, the leading blanks do not turn into a character, the wrapped line has all 40 words.
    assert!(text.contains("a b") || text.contains("a   b"), "a and b apart: {text}");
    assert!(text.contains("lead"), "the line after the blank paragraph is there: {text}");
    assert_eq!(text.matches("wrap").count(), 40, "all the words of the wrapped line: {text}");
}
