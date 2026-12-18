// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0192 Phase H Wave 1 H0-b T26 & T29 (`tasks/doc/test-design/K0192-phase-h1-vml-compat-varfont.md`):
//! Exporting a DOCX containing Windows standard variable font `Bahnschrift` (Light / Regular / SemiBold / Bold)
//! and static control font `Calibri` (Regular / Bold) via `ibisOffice --export pdf` & `--export png`:
//! 1. Produces monotonically increasing 150 DPI ink density (`Light < Regular < SemiBold < Bold`, `Bold >= Regular + 5%`),
//! 2. Emits distinct `/FontDescriptor /StemV` values and `head.macStyle` Bold flags inside the embedded `FontFile2`
//!    TrueType subsets so Bold variable instances are never misreported as Regular (400),
//! 3. Keeps static `Calibri` Regular / Bold regression-free.

#![cfg(all(windows, feature = "export"))]

use std::path::Path;
use std::process::Command;

use ibis_ooxml::zip::Writer;

fn build_h0b_varfont_docx() -> Vec<u8> {
    let content_types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/fontTable.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.fontTable+xml"/>
</Types>"#;

    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#;

    let doc_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/fontTable" Target="fontTable.xml"/>
</Relationships>"#;

    let font_table = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:fonts xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:font w:name="Bahnschrift"/>
  <w:font w:name="Bahnschrift Light"/>
  <w:font w:name="Bahnschrift SemiBold"/>
  <w:font w:name="Calibri"/>
</w:fonts>"#;

    let sample = "HHHHH MMMMM WWWWW 0123456789";
    let para = |font: &str, bold: bool| -> String {
        let b = if bold { "<w:b/><w:bCs/>" } else { "" };
        format!(
            r#"<w:p><w:pPr><w:spacing w:before="120" w:after="240" w:line="480" w:lineRule="exact"/></w:pPr><w:r><w:rPr><w:rFonts w:ascii="{font}" w:hAnsi="{font}" w:cs="{font}"/>{b}<w:sz w:val="36"/><w:szCs w:val="36"/></w:rPr><w:t>{sample}</w:t></w:r></w:p>"#
        )
    };

    let body = [
        para("Bahnschrift Light", false),
        para("Bahnschrift", false),
        para("Bahnschrift SemiBold", false),
        para("Bahnschrift", true),
        para("Calibri", false),
        para("Calibri", true),
    ]
    .concat();

    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
    {body}
    <w:sectPr><w:pgSz w:w="12240" w:h="15840"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr>
  </w:body>
</w:document>"#
    );

    let mut w = Writer::new();
    for (name, bytes) in [
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", root_rels.as_bytes()),
        ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
        ("word/fontTable.xml", font_table.as_bytes()),
        ("word/document.xml", document.as_bytes()),
    ] {
        w.add(name, Default::default(), bytes).unwrap();
    }
    w.finish().unwrap()
}

/// Extract embedded TrueType `head.macStyle` values from every FlateDecode FontFile2 stream in `pdf`.
fn embedded_ttf_mac_styles(pdf: &[u8]) -> Vec<u16> {
    let mut styles = Vec::new();
    let needle = b"stream";
    let mut pos = 0;
    while pos + needle.len() < pdf.len() {
        let Some(rel) = pdf[pos..].windows(needle.len()).position(|w| w == needle) else { break };
        let after = pos + rel + needle.len();
        let data_start = if pdf.get(after..after + 2) == Some(b"\r\n") {
            after + 2
        } else if pdf.get(after) == Some(&b'\n') {
            after + 1
        } else {
            pos = after;
            continue;
        };
        let end_needle = b"endstream";
        let Some(end_rel) = pdf[data_start..].windows(end_needle.len()).position(|w| w == end_needle) else {
            break;
        };
        let raw = &pdf[data_start..data_start + end_rel];
        let trimmed = raw.strip_suffix(b"\r\n").or_else(|| raw.strip_suffix(b"\n")).unwrap_or(raw);
        if let Ok(decoded) = miniz_oxide::inflate::decompress_to_vec_zlib(trimmed)
            && decoded.len() >= 64
            && decoded.get(0..4) == Some(&[0x00, 0x01, 0x00, 0x00])
        {
            let num_tables = u16::from_be_bytes([decoded[4], decoded[5]]) as usize;
            for i in 0..num_tables {
                let rec = 12 + 16 * i;
                if decoded.get(rec..rec + 4) == Some(b"head")
                    && let Some(off_bytes) = decoded.get(rec + 8..rec + 12)
                {
                    let head_off = u32::from_be_bytes([off_bytes[0], off_bytes[1], off_bytes[2], off_bytes[3]]) as usize;
                    if let Some(mac_bytes) = decoded.get(head_off + 44..head_off + 46) {
                        styles.push(u16::from_be_bytes([mac_bytes[0], mac_bytes[1]]));
                    }
                }
            }
        }
        pos = data_start + end_rel + end_needle.len();
    }
    styles
}

#[test]
fn k0192_t26_varfont_pdf_descriptor_macstyle_and_ink_density() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/k0192-h0b-t26");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let docx_path = dir.join("h0b_r2_varfont_ft.docx");
    std::fs::write(&docx_path, build_h0b_varfont_docx()).unwrap();

    // 1. Export vector PDF via CLI.
    let pdf_out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "pdf", "--out-dir"])
        .arg(&dir)
        .arg(&docx_path)
        .output()
        .expect("run ibisOffice --export pdf");
    assert!(
        pdf_out.status.success(),
        "T26: --export pdf failed: stderr={}",
        String::from_utf8_lossy(&pdf_out.stderr)
    );
    let pdf_bytes = std::fs::read(dir.join("h0b_r2_varfont_ft.pdf")).expect("read exported PDF");
    let pdf_text = String::from_utf8_lossy(&pdf_bytes);

    // krilla writes `/StemV` from `10 + 0.244 * (usWeightClass - 50)`:
    // Light 300 -> 71, Regular 400 -> 95.4, SemiBold 600 -> 144.2, Bold 700 -> 168.6.
    assert!(pdf_text.contains("/StemV 71"), "T26: Bahnschrift Light (300) /StemV 71 missing");
    assert!(pdf_text.contains("/StemV 95.4"), "T26: Regular (400) /StemV 95.4 missing");
    assert!(pdf_text.contains("/StemV 144.2"), "T26: Bahnschrift SemiBold (600) /StemV 144.2 missing");
    assert!(pdf_text.contains("/StemV 168.6"), "T26: Bold (700) /StemV 168.6 missing");

    // Embedded FontFile2 subsets: at least 3 Bold subsets (Bahnschrift SemiBold, Bahnschrift Bold, Calibri Bold)
    // and at least 3 non-Bold subsets (Bahnschrift Light, Bahnschrift Regular, Calibri Regular).
    let mac_styles = embedded_ttf_mac_styles(&pdf_bytes);
    let bold_subsets = mac_styles.iter().filter(|&&m| (m & 0x0001) != 0).count();
    let non_bold_subsets = mac_styles.iter().filter(|&&m| (m & 0x0001) == 0).count();
    assert!(
        bold_subsets >= 3 && non_bold_subsets >= 3,
        "T26: expected >=3 bold and >=3 non-bold embedded FontFile2 head.macStyle flags, got bold={bold_subsets}, non_bold={non_bold_subsets} (all={mac_styles:?})"
    );

    // 2. Export 150 DPI PNG and verify monotonic ink density for Bahnschrift weights + Calibri control.
    let png_dir = dir.join("png");
    std::fs::create_dir_all(&png_dir).unwrap();
    let png_out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .args(["--export", "png", "--dpi", "150", "--out-dir"])
        .arg(&png_dir)
        .arg(&docx_path)
        .output()
        .expect("run ibisOffice --export png");
    assert!(
        png_out.status.success(),
        "T26: --export png failed: stderr={}",
        String::from_utf8_lossy(&png_out.stderr)
    );
    let png_path = std::fs::read_dir(&png_dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "png"))
        .expect("exported PNG page 1");
    let img = image::open(&png_path).expect("decode PNG").to_rgb8();
    let (w, h) = img.dimensions();

    // Locate the 6 horizontal text bands by scanning row ink counts.
    let mut bands: Vec<(u32, u32)> = Vec::new();
    let mut in_band: Option<u32> = None;
    for y in 0..h {
        let dark = (0..w).filter(|&x| {
            let p = img.get_pixel(x, y).0;
            u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2]) < 700
        }).count();
        if dark > 5 {
            if in_band.is_none() {
                in_band = Some(y);
            }
        } else if let Some(start) = in_band.take() {
            if y - start >= 6 {
                bands.push((start, y));
            }
        }
    }
    if let Some(start) = in_band {
        bands.push((start, h));
    }
    assert_eq!(bands.len(), 6, "T26: expected 6 text bands (4 Bahnschrift + 2 Calibri), got {bands:?}");

    let band_ink: Vec<f64> = bands
        .iter()
        .map(|&(y0, y1)| {
            let mut dark_sum = 0.0f64;
            let mut x_min = w;
            let mut x_max = 0u32;
            for y in y0..y1 {
                for x in 0..w {
                    let p = img.get_pixel(x, y).0;
                    let lum = (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / (3.0 * 255.0);
                    if lum < 0.92 {
                        x_min = x_min.min(x);
                        x_max = x_max.max(x);
                        dark_sum += 1.0 - lum;
                    }
                }
            }
            let area = f64::from((y1 - y0).max(1)) * f64::from((x_max.saturating_sub(x_min) + 1).max(1));
            100.0 * dark_sum / area
        })
        .collect();

    let (b_light, b_reg, b_semi, b_bold, c_reg, c_bold) =
        (band_ink[0], band_ink[1], band_ink[2], band_ink[3], band_ink[4], band_ink[5]);
    assert!(
        b_light < b_reg && b_reg < b_semi && b_semi < b_bold,
        "T26: Bahnschrift ink density must increase monotonically: Light={b_light:.2}%, Reg={b_reg:.2}%, SemiBold={b_semi:.2}%, Bold={b_bold:.2}%"
    );
    assert!(
        b_bold >= b_reg + 5.0,
        "T26: Bahnschrift Bold ({b_bold:.2}%) must exceed Regular ({b_reg:.2}%) by >= 5 percentage points"
    );
    assert!(
        c_bold >= c_reg + 4.0,
        "T26: static Calibri Bold ({c_bold:.2}%) must exceed Regular ({c_reg:.2}%) (non-regression)"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
