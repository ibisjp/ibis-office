// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0172 T60, T61, T63 (R12, D4=A): PDF and PNG exports are completely unaffected by the
//! `xlsx.grid.limited` display setting (0 difference between limited grid OFF and ON).
#![cfg(windows)]
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build_workbook(grid_lines_print: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).unwrap();
    let mut pkg = ibis_ooxml::Package::open(blank).unwrap();
    // Define _ibis_grid = $A$1:$H$10 (8x10 limited grid) on Sheet1.
    let wb = String::from_utf8(pkg.read("xl/workbook.xml").unwrap()).unwrap();
    let wb = wb.replace(
        "</workbook>",
        r#"<definedNames><definedName name="_ibis_grid" localSheetId="0" hidden="1">Sheet1!$A$1:$H$10</definedName></definedNames></workbook>"#,
    );
    pkg.set_bytes("xl/workbook.xml", wb.into_bytes());

    let po = if grid_lines_print { r#"<printOptions gridLines="1"/>"# } else { "" };
    let sheet_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetFormatPr baseColWidth="10" defaultRowHeight="18.75"/>
  <sheetData>
    <row r="1"><c r="A1" t="inlineStr"><is><t>Item</t></is></c><c r="F1" t="inlineStr"><is><t>Total</t></is></c></row>
    <row r="6"><c r="A6" t="inlineStr"><is><t>Row6</t></is></c><c r="F6"><v>123</v></c></row>
  </sheetData>
  {po}
  <pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/>
</worksheet>"#
    );
    pkg.set_bytes("xl/worksheets/sheet1.xml", sheet_xml.into_bytes());
    pkg.save(ibis_formats::SaveOptions::default()).unwrap()
}

fn export_with_setting(xlsx: &Path, dir: &Path, fmt: &str, limited: bool) -> PathBuf {
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let settings_dir = dir.join("settings");
    std::fs::create_dir_all(&settings_dir).unwrap();
    std::fs::write(
        settings_dir.join("settings.json"),
        format!(r#"{{"xlsx.grid.limited":"{}"}}"#, if limited { "1" } else { "0" }),
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
        .env("IBIS_SETTINGS_DIR", &settings_dir)
        .args(["--export", fmt, "--out-dir"])
        .arg(dir)
        .arg(xlsx)
        .output()
        .expect("run ibisOffice --export");
    assert!(out.status.success(), "export {fmt} failed: {}", String::from_utf8_lossy(&out.stderr));
    let stem = xlsx.file_stem().unwrap().to_string_lossy();
    if fmt == "pdf" {
        dir.join(format!("{stem}.pdf"))
    } else {
        dir.join(format!("{stem}-01.png"))
    }
}

#[test]
fn k0172_t60_t61_t63_pdf_and_png_export_unaffected_by_limited_grid() {
    let base = root().join("target/k0172-export-test");
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    for (tag, grid_lines_print) in [("t60_normal", false), ("t61_gridlines", true)] {
        let xlsx = base.join(format!("{tag}.xlsx"));
        std::fs::write(&xlsx, build_workbook(grid_lines_print)).unwrap();

        // PDF: page count and rendered scene commands must match between limited OFF and ON.
        let pdf_off = export_with_setting(&xlsx, &base.join(format!("{tag}_pdf_off")), "pdf", false);
        let pdf_on = export_with_setting(&xlsx, &base.join(format!("{tag}_pdf_on")), "pdf", true);
        let mut doc_off = ibis_office_pdf::PdfViewerState::open(std::fs::read(&pdf_off).unwrap()).unwrap();
        let mut doc_on = ibis_office_pdf::PdfViewerState::open(std::fs::read(&pdf_on).unwrap()).unwrap();
        assert_eq!(doc_off.page_count(), doc_on.page_count(), "{tag}: PDF page count differs");
        for p in 0..doc_off.page_count() {
            let s_off = doc_off.page_scene(p).unwrap();
            let s_on = doc_on.page_scene(p).unwrap();
            assert_eq!(s_off.display_list, s_on.display_list, "{tag} page {p}: PDF display_list differs");
        }

        // T63: PNG export (1st page) byte-for-byte / pixel-for-pixel identical.
        let png_off = export_with_setting(&xlsx, &base.join(format!("{tag}_png_off")), "png", false);
        let png_on = export_with_setting(&xlsx, &base.join(format!("{tag}_png_on")), "png", true);
        let im_off = image::open(&png_off).unwrap().to_rgba8();
        let im_on = image::open(&png_on).unwrap().to_rgba8();
        assert_eq!(im_off.dimensions(), im_on.dimensions(), "{tag}: PNG dimensions differ");
        assert_eq!(im_off.as_raw(), im_on.as_raw(), "{tag}: PNG pixels differ between limited grid OFF and ON");
    }
    let _ = std::fs::remove_dir_all(&base);
}
