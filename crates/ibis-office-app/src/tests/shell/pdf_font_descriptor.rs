// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #188: the `/FontDescriptor` of a font in the PDF carries the numbers Word writes (`/Ascent` = hhea ascender, `/Descent` = typo
//! descender, `/CapHeight` = typo ascender, in 1000 per em), read back from a PDF that krilla wrote.

use krilla::Document;
use krilla::geom::Point;
use krilla::page::PageSettings;
use krilla::text::{Font, GlyphId, KrillaGlyph};

/// Writes one glyph in the face of `data` the way the exporter registers it, and returns what the PDF's `/FontDescriptor` says.
fn descriptor(data: &[u8], index: u32) -> (f32, f32, f32) {
    let font = match crate::pdf_vector::descriptor_metrics_font(data, index) {
        Some(patched) => Font::new(std::sync::Arc::new(patched).into(), index).unwrap(),
        None => Font::new(std::sync::Arc::new(data.to_vec()).into(), index).unwrap(),
    };
    let mut document = Document::new();
    let mut page = document.start_page_with(PageSettings::from_wh(100.0, 100.0).unwrap());
    let mut surface = page.surface();
    // Glyph 3 is some glyph; the descriptor does not depend on which.
    surface.draw_glyphs(Point::from_xy(10.0, 50.0), &[KrillaGlyph::new(GlyphId::new(3), 0.5, 0.0, 0.0, 0.0, 0..1, None)], font, "a", 12.0, false);
    surface.finish();
    page.finish();
    let pdf = document.finish().unwrap();
    let text = String::from_utf8_lossy(&pdf);
    let number = |key: &str| -> f32 {
        let at = text.find(&format!("/{key} ")).unwrap_or_else(|| panic!("no /{key}"));
        text[at + key.len() + 2..].split(|c: char| c.is_whitespace() || c == '/' || c == '>').next().unwrap().parse().unwrap()
    };
    (number("Ascent"), number("Descent"), number("CapHeight"))
}

fn near(got: (f32, f32, f32), want: (f32, f32, f32)) {
    assert!((got.0 - want.0).abs() < 1.0 && (got.1 - want.1).abs() < 1.0 && (got.2 - want.2).abs() < 1.0, "{got:?} wanted {want:?}");
}

/// Office's own fonts, where this Mac has them (the Office for Mac bundle): the values are Word's PDF's (Meiryo 1060 / -122 / 878, MS Mincho
/// 859 / -141 / 859, Arial 905 / -210 / 728). Does nothing when the files are not there.
#[test]
fn the_font_descriptor_has_the_numbers_word_writes() {
    let dir = std::path::Path::new("/Applications/Microsoft Excel.app/Contents/Resources/DFonts");
    let cases: [(&str, u32, (f32, f32, f32)); 4] = [
        ("meiryo.ttc", 0, (1060.0, -122.0, 878.0)),
        ("msmincho.ttc", 0, (859.0, -141.0, 859.0)),
        ("msgothic.ttc", 0, (859.0, -141.0, 859.0)),
        ("arial.ttf", 0, (905.0, -210.0, 728.0)),
    ];
    let mut checked = 0;
    for (name, index, want) in cases {
        let Ok(data) = std::fs::read(dir.join(name)) else { continue };
        near(descriptor(&data, index), want);
        checked += 1;
    }
    eprintln!("checked {checked} of {} fonts", cases.len());
}

/// A font that ships with the repository (IBM Plex Sans / Carlito): the descriptor follows the same rule from its own tables.
#[test]
fn the_font_descriptor_follows_hhea_and_typo_of_the_bundled_font() {
    use skrifa::raw::TableProvider as _;
    let path = ["fonts/carlito/Carlito-Regular.ttf", "../ibis-office-render/fonts/carlito/Carlito-Regular.ttf"].into_iter().map(|p| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).find(|p| p.exists()).expect("Carlito");
    let data = std::fs::read(path).unwrap();
    let font = skrifa::FontRef::from_index(&data, 0).unwrap();
    let em = f32::from(font.head().unwrap().units_per_em());
    let (hhea, os2) = (font.hhea().unwrap(), font.os2().unwrap());
    let per_1000 = |v: f32| v * 1000.0 / em;
    let want = (per_1000(f32::from(hhea.ascender().to_i16())), per_1000(f32::from(os2.s_typo_descender())), per_1000(f32::from(os2.s_typo_ascender())));
    near(descriptor(&data, 0), want);
}

/// A font's table directory of the tables the Hangul patch reads: `head` (unitsPerEm at 18), `hhea` (numberOfHMetrics at 34) and `hmtx`, and `fvar` when `variable`.
fn font_with_metrics(em: u16, advances: &[u16], variable: bool) -> (Vec<u8>, usize) {
    let mut tables: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
    let mut head = vec![0u8; 54];
    head[18..20].copy_from_slice(&em.to_be_bytes());
    let mut hhea = vec![0u8; 36];
    hhea[34..36].copy_from_slice(&(advances.len() as u16).to_be_bytes());
    let hmtx: Vec<u8> = advances.iter().flat_map(|a| a.to_be_bytes().into_iter().chain([0, 0])).collect();
    tables.push((b"head", head));
    tables.push((b"hhea", hhea));
    tables.push((b"hmtx", hmtx));
    if variable {
        tables.push((b"fvar", vec![0u8; 16]));
    }
    let directory = 12 + 16 * tables.len();
    let mut out = vec![0u8, 1, 0, 0];
    out.extend((tables.len() as u16).to_be_bytes());
    out.extend([0u8; 6]);
    let mut offset = directory;
    let mut hmtx_at = 0;
    for (tag, body) in &tables {
        if *tag == b"hmtx" {
            hmtx_at = offset;
        }
        out.extend(tag.iter());
        out.extend([0u8; 4]);
        out.extend((offset as u32).to_be_bytes());
        out.extend((body.len() as u32).to_be_bytes());
        offset += body.len();
    }
    for (_, body) in &tables {
        out.extend(body);
    }
    (out, hmtx_at)
}

/// #297: the PDF's width of a Hangul syllable that the font draws narrower than the em is made the em (so that the gap the layout leaves between the syllables is part of the glyph, and a
/// program that extracts the text finds the word, not `종 이 상 자`); the other glyphs, a syllable that is already an em wide, and a variable font's are left.
#[test]
fn a_hangul_syllable_narrower_than_the_em_is_made_the_em_wide_in_the_pdf() {
    let (data, hmtx) = font_with_metrics(1000, &[500, 865, 1000, 800], false);
    let characters: std::collections::HashMap<u32, String> = [(0, "a"), (1, "종"), (2, "가"), (3, "이")].into_iter().map(|(g, c)| (g, c.to_string())).collect();
    let patches = crate::pdf_vector::hangul_advance_patches(&data, 0, &characters);
    // Glyph 1 (865) and glyph 3 (800) are patched; glyph 2 is an em already; glyph 0 is Latin.
    let mut got = patches.clone();
    got.sort();
    assert_eq!(got, vec![(hmtx + 4, 1000u16.to_be_bytes()), (hmtx + 12, 1000u16.to_be_bytes())], "{patches:?}");
    let (variable, _) = font_with_metrics(1000, &[500, 865], true);
    assert!(crate::pdf_vector::hangul_advance_patches(&variable, 0, &characters).is_empty(), "a variable font is left");
}
