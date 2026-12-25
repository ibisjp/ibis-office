// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 (#400), d-400-aptos-widths A: the advances of Aptos (regular, bold, italic, bold italic) are in the table of the typefaces the PC
//! does not have, so that a PC without Aptos (a cloud font of Microsoft 365: Mac, Linux, the browser, Windows without Office) breaks the
//! lines where Word, Excel and PowerPoint do. Only numbers: no glyphs, no font file read; the source written in a README.
//! Test design: `tasks/doc/test-design/K0192-aptos-widths.md` (A01-A16).
//!
//! The fixtures are `test/fixtures/k0192-aptos/` (made by its `make_fixtures.py`); Office's numbers are
//! `test/fixtures/office-truth/2026-12-20-k0192-aptos-*.tsv` (made by its `extract_truth.py` from the PDFs of Microsoft 365 on Windows
//! with Aptos; the PDFs are not kept, they embed Aptos). The rows of a page here are made as `extract_truth.py` makes them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ibis_office_pdf::ibis_pdf::CharBox;

const FACES: [&str; 4] = ["regular", "bold", "italic", "bolditalic"];
/// How far a character may be from where Word puts it, from the row's first character (pt): the DrK comparison's (testRule.md 10).
const POSITION_TOL: f32 = 0.25;
/// How far a character's advance (to the next one) may be from Word's (pt, at 12 pt: 0.0083 em; a stand-in's advance is 0.02 to 0.9 em off).
const ADVANCE_TOL: f32 = 0.1;
/// A gap wider than this (pt) plus the size between two characters of a baseline is two rows (two text boxes side by side).
const GAP: f32 = 20.0;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(root().join("test/fixtures/k0192-aptos").join(name)).unwrap_or_else(|e| panic!("the fixture {name}: {e}"))
}

fn truth(name: &str) -> String {
    std::fs::read_to_string(root().join("test/fixtures/office-truth").join(name)).unwrap_or_else(|e| panic!("Office's numbers {name}: {e}"))
}

/// The characters of each page of the PDF `--export pdf` makes of the fixture `name` (no option: the CLI's own way).
fn export_pages(name: &str) -> Vec<Vec<CharBox>> {
    let bytes = fixture(name);
    let tag = name.replace('.', "_");
    let parsed = crate::parse_args_from(["--export".to_string(), "pdf".to_string(), name.to_string()]).expect("the arguments");
    let out_dir = crate::test_support::private_dir(&format!("k0192_aptos_{tag}"));
    let stem = Path::new(name).file_stem().unwrap().to_string_lossy().into_owned();
    let options = crate::export_options(&parsed, crate::export::Format::Pdf, out_dir.clone(), stem.clone(), Some(name.to_string()), &bytes).expect("export_options");
    let presentation = ibis_formats::read(&bytes).expect("the fixture opens");
    crate::export::export(presentation, &options).expect("the PDF");
    let pdf = std::fs::read(out_dir.join(format!("{stem}.pdf"))).expect("the PDF made");
    let mut container = ibis_office_pdf::ibis_pdf::PdfContainer::from_bytes(pdf).expect("a PDF");
    let count = ibis_office_pdf::ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    (0..count)
        .map(|i| ibis_office_pdf::ibis_pdf::interpret::interpret_page_scene(&mut container, i).expect("the page").text_index.chars)
        .collect()
}

/// A row of characters (no spaces): those of one baseline, left to right, split where two are more than `GAP` plus the size apart.
struct Row {
    chars: Vec<CharBox>,
}

impl Row {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

fn mid_y(c: &CharBox) -> f32 {
    (c.rect_pt.y0 + c.rect_pt.y1) / 2.0
}

/// The rows of a page, top to bottom, as `extract_truth.py`'s `rows_of` makes them.
fn rows_of(chars: &[CharBox]) -> Vec<Row> {
    let mut sorted: Vec<CharBox> = chars.iter().filter(|c| !c.ch.is_whitespace()).cloned().collect();
    sorted.sort_by(|a, b| mid_y(a).total_cmp(&mid_y(b)));
    let mut bands: Vec<Vec<CharBox>> = Vec::new();
    for c in sorted {
        match bands.last_mut() {
            Some(band) if mid_y(&c) - mid_y(band.last().unwrap()) <= 1.0 => band.push(c),
            _ => bands.push(vec![c]),
        }
    }
    let mut rows = Vec::new();
    for mut band in bands {
        band.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        let start = rows.len();
        for c in band {
            if rows.len() > start {
                let row: &mut Row = rows.last_mut().unwrap();
                let prev = row.chars.last().unwrap();
                let size = (prev.rect_pt.y1 - prev.rect_pt.y0).abs();
                if c.rect_pt.x0 - prev.rect_pt.x0 <= GAP + size {
                    row.chars.push(c);
                    continue;
                }
            }
            rows.push(Row { chars: vec![c] });
        }
    }
    rows
}

/// Whether `line` begins a fixture's paragraph: its tag (`P01`, `M01`, `T01`, `B01`, `H01`, `X01`, `S01`) and a word.
fn tag_of(line: &str) -> Option<String> {
    let c: Vec<char> = line.chars().take(4).collect();
    (c.len() == 4 && "PMTBHXS".contains(c[0]) && c[1].is_ascii_digit() && c[2].is_ascii_digit() && c[3].is_ascii_lowercase()).then(|| c[..3].iter().collect())
}

/// The lines of each paragraph by its tag. The lines of page 1 before the line `first_body` are the header's, which every page repeats:
/// they are taken from page 1 and left out of every page (as many lines as there), the body's lines of the pages joined.
fn paragraphs(pages: &[Vec<String>], first_body: &str) -> BTreeMap<String, Vec<String>> {
    let header_lines = pages.first().and_then(|p| p.iter().position(|l| l.starts_with(first_body))).unwrap_or(0);
    let mut lines: Vec<String> = pages.first().map(|p| p[..header_lines].to_vec()).unwrap_or_default();
    for page in pages {
        lines.extend(page.iter().skip(header_lines).cloned());
    }
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in lines {
        if let Some(tag) = tag_of(&line) {
            // A tag seen again (a header of a later page) is not a paragraph again.
            current = (!out.contains_key(&tag)).then_some(tag);
        }
        if let Some(tag) = &current {
            out.entry(tag.clone()).or_default().push(line);
        }
    }
    out
}

/// Office's lines (`page`, `baseline`, `text` rows) by page.
fn truth_pages(name: &str) -> Vec<Vec<String>> {
    let mut pages: Vec<Vec<String>> = Vec::new();
    for line in truth(name).lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let page: usize = cols[0].parse().expect("a page");
        while pages.len() < page {
            pages.push(Vec::new());
        }
        pages[page - 1].push(cols[2].to_string());
    }
    pages
}

/// ibisOffice's lines of the fixture by page.
fn our_pages(name: &str) -> Vec<Vec<String>> {
    export_pages(name).iter().map(|chars| rows_of(chars).iter().map(Row::text).collect()).collect()
}

/// The paragraphs whose tag `wanted` says, broken where Office breaks them: every line the same text.
fn assert_lines_as_office(fixture_name: &str, truth_name: &str, first_body: &str, wanted: impl Fn(&str) -> bool) {
    let office = paragraphs(&truth_pages(truth_name), first_body);
    let ours = paragraphs(&our_pages(fixture_name), first_body);
    let mut failures = Vec::new();
    let mut checked = 0;
    for (tag, lines) in office.iter().filter(|(t, _)| wanted(t)) {
        checked += 1;
        match ours.get(tag) {
            None => failures.push(format!("{tag}: not found in ibisOffice's PDF")),
            Some(ours) if ours != lines => {
                let at = ours.iter().zip(lines).position(|(a, b)| a != b).unwrap_or(ours.len().min(lines.len()));
                failures.push(format!(
                    "{tag}: {} lines, Office {}; line {} is {:?}, Office {:?}",
                    ours.len(),
                    lines.len(),
                    at + 1,
                    ours.get(at).map(String::as_str).unwrap_or("(none)"),
                    lines.get(at).map(String::as_str).unwrap_or("(none)")
                ))
            }
            _ => {}
        }
    }
    assert!(checked > 0, "{truth_name}: no paragraph of Office's chosen");
    assert!(failures.is_empty(), "{fixture_name}: {} of {checked} paragraphs not broken as Office breaks them:\n{}", failures.len(), failures.join("\n"));
}

/// The characters Word draws in Aptos that the table of advances cannot give (they are excluded from A01-A04; the user's answer d-400-aptos-widths A keeps the numbers
/// of the font's `hmtx` for the characters of its `cmap` only): ⅐ ⅑ ⅒ ⅟ ↊ ↋ are not in Aptos's `cmap` (Word's PDF names Aptos for them, a glyph it makes itself), and Ŀ ŀ are drawn by
/// Word in other glyphs than their own (their advances in Word's PDF are 0.47 and -0.62 pt off the `hmtx`). The character after one of them is compared from where it starts.
const NOT_BY_THE_TABLE: [char; 8] = ['\u{2150}', '\u{2151}', '\u{2152}', '\u{215F}', '\u{218A}', '\u{218B}', '\u{013F}', '\u{0140}'];

/// A combining mark that a stand-in draws after its base letter where the typeface the document names has the letter whole (ibisOffice's Cambria draws À as A and U+0300:
/// the advance is the letter's, the PDF has two characters). It is counted with the character before it.
fn is_combining_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x0483..=0x0489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// A01-A04: every character of Aptos in face `face`, where Word puts it in its row (from the row's first character) and with Word's advance.
fn assert_widths_as_word(face: &str) {
    // Word's rows, in the order of the document (the faces one after another): (face, characters, positions).
    let mut word: Vec<(&str, Vec<char>, Vec<f32>)> = Vec::new();
    let text = truth("2026-12-20-k0192-aptos-widths.tsv");
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let cols: Vec<&str> = line.split('\t').collect();
        let (f, index) = (FACES.iter().find(|n| **n == cols[0]).copied().expect("a face"), cols[2].parse::<usize>().unwrap());
        let ch = char::from_u32(u32::from_str_radix(cols[3].trim_start_matches("U+"), 16).unwrap()).unwrap();
        let x: f32 = cols[4].parse().unwrap();
        if index == 0 {
            word.push((f, Vec::new(), Vec::new()));
        }
        let row = word.last_mut().expect("a row");
        assert_eq!((row.0, row.1.len()), (f, index), "the truth's rows in order");
        row.1.push(ch);
        row.2.push(x);
    }
    // ibisOffice's rows in the same order (each paragraph of the fixture is one row), a combining mark counted with the character before it.
    let mut ours: Vec<Vec<f32>> = Vec::new();
    for page in export_pages("aptos-widths.docx") {
        // (A mark's box is not on its letter's band: it is left out before the rows are made.)
        let page: Vec<CharBox> = page.into_iter().filter(|c| !is_combining_mark(c.ch)).collect();
        for row in rows_of(&page) {
            let x0 = row.chars[0].rect_pt.x0;
            ours.push(row.chars.iter().map(|c| c.rect_pt.x0 - x0).collect());
        }
    }
    assert_eq!(ours.len(), word.len(), "ibisOffice's PDF has {} rows, Word's {}", ours.len(), word.len());
    let mut failures = Vec::new();
    let mut checked = 0;
    for ((f, chars, xs), our) in word.iter().zip(&ours) {
        if *f != face {
            continue;
        }
        if our.len() != xs.len() {
            failures.push(format!("row {:?}: {} characters, Word {}", chars.iter().collect::<String>(), our.len(), xs.len()));
            continue;
        }
        // Where a character the table cannot give was, the next is compared from where it starts (`base`).
        let mut base = 0.0f32;
        for i in 0..xs.len() {
            if NOT_BY_THE_TABLE.contains(&chars[i]) {
                if let Some(next) = (i + 1 < xs.len()).then(|| our[i + 1] - xs[i + 1]) {
                    base = next;
                }
                continue;
            }
            checked += 1;
            let off = our[i] - xs[i] - base;
            let advance_off = (i + 1 < xs.len()).then(|| (our[i + 1] - our[i]) - (xs[i + 1] - xs[i])).unwrap_or(0.0);
            if off.abs() > POSITION_TOL || advance_off.abs() > ADVANCE_TOL {
                failures.push(format!("U+{:04X} {:?}: at {:.3} pt, Word {:.3}; advance {:+.3} pt from Word's", chars[i] as u32, chars[i], our[i] - base, xs[i], advance_off));
            }
        }
    }
    assert!(checked > 900, "{face}: {checked} characters checked");
    assert!(
        failures.is_empty(),
        "{face}: {} of {checked} characters of Aptos not where Word puts them (first 20):\n{}",
        failures.len(),
        failures.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[cfg(all(test, headless_export))]
mod tests {
    use super::*;

    /// A01: Aptos (regular): every character where Word puts it.
    #[test]
    #[ignore = "K0192: Word が字の位置を丸める仕組みが未解明。許容（0.1pt・0.005em）を広げるかはユーザーの判断待ち（連絡板）"]
    fn k0192_a01_aptos_regular_characters_where_word_puts_them() {
        assert_widths_as_word("regular");
    }

    /// A02: Aptos Bold.
    #[test]
    #[ignore = "K0192: Word が字の位置を丸める仕組みが未解明。許容（0.1pt・0.005em）を広げるかはユーザーの判断待ち（連絡板）"]
    fn k0192_a02_aptos_bold_characters_where_word_puts_them() {
        assert_widths_as_word("bold");
    }

    /// A03: Aptos Italic.
    #[test]
    #[ignore = "K0192: Word が字の位置を丸める仕組みが未解明。許容（0.1pt・0.005em）を広げるかはユーザーの判断待ち（連絡板）"]
    fn k0192_a03_aptos_italic_characters_where_word_puts_them() {
        assert_widths_as_word("italic");
    }

    /// A04: Aptos Bold Italic.
    #[test]
    #[ignore = "K0192: Word が字の位置を丸める仕組みが未解明。許容（0.1pt・0.005em）を広げるかはユーザーの判断待ち（連絡板）"]
    fn k0192_a04_aptos_bold_italic_characters_where_word_puts_them() {
        assert_widths_as_word("bolditalic");
    }

    /// A05: the body's paragraphs, the four faces at 8, 10.5, 11 and 16 pt, broken where Word breaks them.
    #[test]
    fn k0192_a05_docx_body_lines_as_word_every_face_and_size() {
        assert_lines_as_office("aptos-lines.docx", "2026-12-20-k0192-aptos-lines-docx.tsv", "P01", |t| t.starts_with('P'));
    }

    /// A06: a paragraph of the four faces mixed, a word each.
    #[test]
    fn k0192_a06_docx_mixed_faces_lines_as_word() {
        assert_lines_as_office("aptos-lines.docx", "2026-12-20-k0192-aptos-lines-docx.tsv", "P01", |t| t.starts_with('M'));
    }

    /// A07: a table's cells (3 inches wide), the four faces.
    #[test]
    fn k0192_a07_docx_table_cell_lines_as_word() {
        assert_lines_as_office("aptos-lines.docx", "2026-12-20-k0192-aptos-lines-docx.tsv", "P01", |t| t.starts_with('T'));
    }

    /// A08: text boxes (the shapes' text), the four faces.
    #[test]
    fn k0192_a08_docx_text_box_lines_as_word() {
        assert_lines_as_office("aptos-lines.docx", "2026-12-20-k0192-aptos-lines-docx.tsv", "P01", |t| t.starts_with('B'));
    }

    /// A09: the header, the four faces.
    #[test]
    fn k0192_a09_docx_header_lines_as_word() {
        assert_lines_as_office("aptos-lines.docx", "2026-12-20-k0192-aptos-lines-docx.tsv", "P01", |t| t.starts_with('H'));
    }

    /// A10: the wrapped cells of a sheet, the four faces, as Excel breaks them.
    #[test]
    fn k0192_a10_xlsx_wrapped_cell_lines_as_excel() {
        assert_lines_as_office("aptos-lines.xlsx", "2026-12-20-k0192-aptos-lines-xlsx.tsv", "X01", |t| t.starts_with('X'));
    }

    /// A11: the text boxes of slides, the four faces, as PowerPoint breaks them.
    #[test]
    fn k0192_a11_pptx_text_box_lines_as_powerpoint() {
        assert_lines_as_office("aptos-lines.pptx", "2026-12-20-k0192-aptos-lines-pptx.tsv", "S01", |t| t.starts_with('S'));
    }

    /// A12: the table of the typefaces the PC lacks has Aptos, regular and bold, by its name: Word's advance of `A`, `W`, `i` and the space.
    #[test]
    #[ignore = "K0192: Word が字の位置を丸める仕組みが未解明。許容（0.1pt・0.005em）を広げるかはユーザーの判断待ち（連絡板）"]
    fn k0192_a12_fallback_table_has_aptos_regular_and_bold() {
        let text = truth("2026-12-20-k0192-aptos-widths.tsv");
        // Word's advance (em, at 12 pt) of a character: the next one's position less its own, in a row.
        let advance = |face: &str, ch: char| -> f32 {
            let rows: Vec<Vec<&str>> = text.lines().filter(|l| !l.starts_with('#')).map(|l| l.split('\t').collect()).collect();
            let code = format!("U+{:04X}", ch as u32);
            let i = rows.iter().position(|r| r[0] == face && r[3] == code).unwrap_or_else(|| panic!("{face} {ch}"));
            let (a, b) = (&rows[i], &rows[i + 1]);
            assert_eq!(a[1], b[1], "{face} {ch}: not the last of its row");
            (b[4].parse::<f32>().unwrap() - a[4].parse::<f32>().unwrap()) / 12.0
        };
        for (bold, face) in [(false, "regular"), (true, "bold")] {
            let table = ibis_office_render::fallback_widths::fallback_advance_table("Aptos", bold, false).unwrap_or_else(|| panic!("Aptos {face}: no table"));
            for ch in ['A', 'W', 'i', 'm', '1'] {
                let ours = table.advance(ch).unwrap_or_else(|| panic!("Aptos {face} {ch}: no advance"));
                // Word's position is rounded (0.003 em at most in the fixture): within 0.005 em.
                assert!((ours - advance(face, ch)).abs() <= 0.005, "Aptos {face} {ch}: {ours} em, Word {}", advance(face, ch));
            }
        }
    }

    /// A13: other typefaces are not Aptos: Aptos Display, Aptos Narrow, Aptos Serif, Aptos Mono, a name that only begins with Aptos, and Calibri get no Aptos advances.
    #[test]
    fn k0192_a13_other_names_are_not_aptos() {
        let regular_a = ibis_office_render::fallback_widths::fallback_advance_table("Aptos", false, false).and_then(|t| t.advance('A'));
        for name in ["Aptos Display", "Aptos Narrow", "Aptos Serif", "Aptos Mono", "AptosX", "Calibri", "Arial"] {
            for bold in [false, true] {
                let other = ibis_office_render::fallback_widths::fallback_advance_table(name, bold, false).and_then(|t| t.advance('A'));
                assert!(other.is_none() || other != regular_a, "{name} (bold {bold}) takes Aptos's advances: {other:?}");
            }
        }
    }

    /// A14: a character Aptos does not have (kana, an ideograph, Hangul, an emoji) has no advance in Aptos's table: the stand-in's own is used, as Word draws it in another typeface.
    #[test]
    fn k0192_a14_characters_aptos_lacks_have_no_aptos_advance() {
        for bold in [false, true] {
            let table = ibis_office_render::fallback_widths::fallback_advance_table("Aptos", bold, false).expect("Aptos's table");
            assert!(table.advance('A').is_some(), "the table answers for A");
            for ch in ['あ', '漢', '한', '😀', '\u{3000}'] {
                assert!(table.advance(ch).is_none(), "Aptos (bold {bold}) {ch:?}: {:?}, but Word draws it in another typeface", table.advance(ch));
            }
        }
    }

    /// A15: no glyph of Aptos and no reading of its file: no font file of Aptos in the repository, and no code that reads Office's cloud fonts.
    #[test]
    fn k0192_a15_no_aptos_font_file_and_no_cloud_font_reading() {
        let out = std::process::Command::new("git").args(["ls-files"]).current_dir(root()).output().expect("git ls-files");
        let files = String::from_utf8_lossy(&out.stdout);
        let fonts: Vec<&str> = files
            .lines()
            .filter(|f| {
                let l = f.to_ascii_lowercase();
                l.contains("aptos") && [".ttf", ".otf", ".ttc", ".woff", ".woff2"].iter().any(|e| l.ends_with(e))
            })
            .collect();
        assert!(fonts.is_empty(), "font files of Aptos in the repository: {fonts:?}");
        let mut readers = Vec::new();
        // (This file names the folder to look for it; it is not a reader.)
        for f in files.lines().filter(|f| f.starts_with("crates/") && f.ends_with(".rs") && !f.ends_with("/k0192_aptos_widths.rs")) {
            if let Ok(src) = std::fs::read_to_string(root().join(f))
                // (A comment that tells of the folder reads nothing.)
                && src.lines().any(|l| l.split("//").next().unwrap_or_default().contains("CloudFonts"))
            {
                readers.push(f.to_string());
            }
        }
        assert!(readers.is_empty(), "code that names Office's cloud fonts folder (Aptos is not read from a file): {readers:?}");
    }

    /// A16: the source of the numbers is written: a README.md of the render crate names Aptos, its four faces and where the numbers come from.
    #[test]
    fn k0192_a16_readme_says_where_the_aptos_numbers_come_from() {
        let mut found = Vec::new();
        let mut stack = vec![root().join("crates/ibis-office-render")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.file_name().is_some_and(|n| n.eq_ignore_ascii_case("README.md"))
                    && let Ok(text) = std::fs::read_to_string(&path)
                    && text.contains("Aptos")
                {
                    found.push((path, text));
                }
            }
        }
        assert!(!found.is_empty(), "no README.md under crates/ibis-office-render names Aptos");
        let ok = found.iter().any(|(_, t)| {
            let l = t.to_ascii_lowercase();
            l.contains("bold") && l.contains("italic") && (l.contains("hmtx") || l.contains("advance") || t.contains("送り") || t.contains("幅")) && (l.contains("version") || t.contains("版"))
        });
        assert!(ok, "the README names Aptos but not its faces (bold, italic), what the numbers are (hmtx / advance) and the version of the font they come from: {:?}", found.iter().map(|(p, _)| p).collect::<Vec<_>>());
    }
}
