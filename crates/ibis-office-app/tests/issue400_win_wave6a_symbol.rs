// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 Wave 6a (Windows): `(3,0)` symbol-font glyphs (`Symbol`, `Wingdings`, `Wingdings 2`, `Wingdings 3`)
//! draw their real `(3,0)` PUA glyph (`U+F000 | code`) instead of `.notdef` (`\0`) tofu or mis-mapped low-byte glyphs
//! (`Symbol` `0x6D` `µ` U+00B5 -> `0xF0B5` `∝`), while preserving the real Unicode character in PDF `/ToUnicode` text.
#![cfg(target_os = "windows")]

use std::path::Path;
use std::process::Command;

use ibis_formats::ibis_ooxml::{Package, SaveOptions};
use ibis_pdf::{CharBox, PdfContainer, interpret};

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

fn build_docx(body_inner: &str) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Document).expect("blank docx");
    let mut pkg = Package::open(blank).expect("open blank docx");
    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="{W_NS}"><w:body>{body_inner}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440" w:header="720" w:footer="720" w:gutter="0"/></w:sectPr></w:body></w:document>"#
    );
    pkg.set_bytes("word/document.xml", doc_xml.into_bytes());
    pkg.save(SaveOptions::default()).expect("save docx")
}

fn export_pdf_chars(name: &str, docx_bytes: &[u8]) -> Vec<CharBox> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/issue400-win-wave6a").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let docx_path = dir.join(format!("{name}.docx"));
    std::fs::write(&docx_path, docx_bytes).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings)
        .env("IBIS_NO_SINGLE_INSTANCE", "1")
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(&docx_path)
        .output()
        .expect("ibisOffice exports pdf");
    assert!(out.status.success(), "ibisOffice failed: {}", String::from_utf8_lossy(&out.stderr));
    let pdf = std::fs::read(dir.join(format!("{name}.pdf"))).expect("pdf exists");
    let mut container = PdfContainer::from_bytes(pdf).expect("pdf parses");
    interpret::interpret_page_scene(&mut container, 0).expect("page 0 interprets").text_index.chars
}

/// Group CharBoxes by line (within 2 pt y1), returning `(text, Vec<CharBox>)` sorted top-to-bottom.
fn lines_of(chars: &[CharBox]) -> Vec<(String, Vec<CharBox>)> {
    let mut lines: Vec<(f32, Vec<CharBox>)> = Vec::new();
    for c in chars {
        if let Some(l) = lines.iter_mut().find(|l| (l.0 - c.rect_pt.y1).abs() < 2.0) {
            l.1.push(c.clone());
        } else {
            lines.push((c.rect_pt.y1, vec![c.clone()]));
        }
    }
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    lines
        .into_iter()
        .map(|(_, mut v)| {
            v.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            let s: String = v.iter().map(|c| c.ch).collect();
            (s, v)
        })
        .collect()
}

/// Gap between marker 'A' right edge and marker 'B' left edge on a line `A<sym>B` (equals the symbol's advance width).
fn inner_advance(line: &[CharBox]) -> f32 {
    let a = line.iter().find(|c| c.ch == 'A').expect("marker A");
    let b = line.iter().rfind(|c| c.ch == 'B').expect("marker B");
    b.rect_pt.x0 - a.rect_pt.x1
}

/// TW6A1: Windows `Symbol` `0x6D` (`µ` U+00B5, via `<w:sym>` and `<w:t>` `U+F06D`), plus `0x74` (`τ`), `0x62` (`β`),
/// `0xB4` (`×`), `0xB8` (`÷`), `0xD8` (`¬`), `0xB7` (`•`) draw real `Symbol` `(3,0)` glyphs with exact Word widths
/// (e.g. `0x6D` `μ` ≈ 6.91 pt at 12 pt, NOT `0xF0B5` `∝` ≈ 8.55 pt) and preserve real Unicode text without `\0` or `\u{f0b5}`.
#[test]
fn tw6a1_windows_symbol_0x6d_and_symbol_codes_draw_real_glyphs_with_unicode_text() {
    let body = concat!(
        // P1: <w:sym w:font="Symbol" w:char="F06D"/> at 12 pt (24 half-pt)
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F06D"/><w:t>B</w:t></w:r></w:p>"#,
        // P2: <w:t> U+F06D in Symbol run at 12 pt
        "<w:p><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t>A</w:t></w:r><w:r><w:rPr><w:rFonts w:ascii=\"Symbol\" w:hAnsi=\"Symbol\"/><w:sz w:val=\"24\"/></w:rPr><w:t>\u{f06d}</w:t></w:r><w:r><w:rPr><w:sz w:val=\"24\"/></w:rPr><w:t>B</w:t></w:r></w:p>",
        // P3: Symbol 0x74 (τ), 0x62 (β), 0xB4 (×), 0xB8 (÷), 0xD8 (¬), 0xB7 (•) at 12 pt
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F074"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F062"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F0B4"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F0B8"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F0D8"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Symbol" w:char="F0B7"/><w:t>B</w:t></w:r></w:p>"#,
    );
    let chars = export_pdf_chars("tw6a1_symbol", &build_docx(body));
    assert!(!chars.iter().any(|c| c.ch == '\0'), "no .notdef NUL in PDF: {chars:?}");
    assert!(!chars.iter().any(|c| c.ch == '\u{f0b5}'), "no mis-mapped proportional-to U+F0B5: {chars:?}");
    let lines = lines_of(&chars);
    assert_eq!(lines.len(), 8, "expected 8 lines, got: {:?}", lines.iter().map(|l| &l.0).collect::<Vec<_>>());

    // Expected Unicode text copied from PDF (matching Word PDF ToUnicode) and Symbol.ttf exact glyph widths at 12 pt:
    // uniF06D (mu): 1180/2048 * 12 = 6.91 pt (vs uniF0B5 proportional-to = 1460/2048 * 12 = 8.55 pt!)
    // uniF074 (tau): 899/2048 * 12 = 5.27 pt (vs .notdef = 7.20 pt!)
    // uniF062 (beta): 1124/2048 * 12 = 6.59 pt
    // uniF0B4 (multiply): 1124/2048 * 12 = 6.59 pt (vs uniF0D7 dot = 3.00 pt!)
    // uniF0B8 (divide): 1124/2048 * 12 = 6.59 pt
    // uniF0D8 (logicalnot): 1460/2048 * 12 = 8.55 pt
    // uniF0B7 (bullet): 942/2048 * 12 = 5.52 pt
    let expected: [(&str, f32, f32); 8] = [
        ("A\u{00b5}B", 6.5, 7.3),
        ("A\u{00b5}B", 6.5, 7.3),
        ("A\u{03c4}B", 4.9, 5.7),
        ("A\u{03b2}B", 6.2, 7.0),
        ("A\u{00d7}B", 6.2, 7.0),
        ("A\u{00f7}B", 6.2, 7.0),
        ("A\u{00ac}B", 8.1, 9.0),
        ("A\u{2022}B", 5.1, 6.0),
    ];
    for (idx, ((got_text, line), (want_text, lo, hi))) in lines.iter().zip(expected.iter()).enumerate() {
        assert_eq!(got_text, want_text, "line {idx}: copied text mismatch");
        let adv = inner_advance(line);
        assert!(adv >= *lo && adv <= *hi, "line {idx} ({want_text}): advance {adv:.2} pt outside [{lo:.2}, {hi:.2}] (wrong glyph or .notdef)");
    }
}

/// TW6A2: Windows `Wingdings`, `Wingdings 2`, `Wingdings 3` `<w:sym>` runs (`F0A8`, `F071`, `F06F`, `F0FC`, `F04A`, `F0E0`,
/// `Wingdings 2` `F052`, `F050`, `F0CD`, `Wingdings 3` `F075`) draw real `(3,0)` glyphs (not `.notdef` 0.5 em tofu `\0`)
/// and preserve real Unicode text in PDF `/ToUnicode`.
#[test]
fn tw6a2_windows_wingdings_wsym_draws_real_glyphs_without_notdef_tofu() {
    let body = concat!(
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F0A8"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F071"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F06F"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F0FC"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F04A"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings" w:char="F0E0"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings 2" w:char="F052"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings 2" w:char="F050"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings 2" w:char="F0CD"/><w:t>B</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:rPr><w:sz w:val="24"/></w:rPr><w:t>A</w:t><w:sym w:font="Wingdings 3" w:char="F075"/><w:t>B</w:t></w:r></w:p>"#,
    );
    let chars = export_pdf_chars("tw6a2_wingdings", &build_docx(body));
    assert!(!chars.iter().any(|c| c.ch == '\0'), "no .notdef NUL in PDF: {chars:?}");
    let lines = lines_of(&chars);
    assert_eq!(lines.len(), 10, "expected 10 lines, got: {:?}", lines.iter().map(|l| &l.0).collect::<Vec<_>>());

    // Wingdings .notdef width is 6.0 pt (0.5 em at 12 pt); all of these real glyphs are wider (>= 7.5 pt) except narrow checks.
    let expected: [(&str, f32); 10] = [
        ("A\u{25fb}B", 8.5),  // Wingdings F0A8 hollow square
        ("A\u{2751}B", 9.0),  // Wingdings F071 3D box
        ("A\u{25a1}B", 9.0),  // Wingdings F06F square
        ("A\u{2713}B", 8.5),  // Wingdings F0FC checkmark
        ("A\u{263a}B", 9.0),  // Wingdings F04A smiley
        ("A\u{2192}B", 9.0),  // Wingdings F0E0 right arrow
        ("A\u{2611}B", 9.0),  // Wingdings 2 F052 boxed check (9cab09c08d)
        ("A\u{2713}B", 7.0),  // Wingdings 2 F050 checkmark
        ("A\u{2715}B", 7.0),  // Wingdings 2 F0CD cross
        ("A\u{25b6}B", 8.0),  // Wingdings 3 F075 right triangle
    ];
    for (idx, ((got_text, line), (want_text, min_adv))) in lines.iter().zip(expected.iter()).enumerate() {
        assert_eq!(got_text, want_text, "line {idx}: copied text mismatch");
        let adv = inner_advance(line);
        assert!(adv >= *min_adv, "line {idx} ({want_text}): advance {adv:.2} pt < {min_adv:.2} pt (looks like 6.0 pt .notdef tofu)");
    }
}
