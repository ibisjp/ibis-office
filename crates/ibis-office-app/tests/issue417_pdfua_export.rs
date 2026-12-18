// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #417 Stage 3 (P2–P6 / D11–D12 / T30–T34 / T38):
//! Real end-to-end Tagged PDF / PDF/UA-1 (`--export pdf-ua-1`) and PDF/A-2a + PDF/UA-1
//! (`--export pdfa-2a`) export tests across DOCX, XLSX, and PPTX.
//!
//! - T30: Accessible DOCX, XLSX, PPTX -> `--export pdf-ua-1` & `--export pdfa-2a` pass `--check pdf-ua` (8/8)
//!   and Matterhorn Protocol 1.1 V2 structure inspection (0 violations).
//! - T31: Exact reading-order structure tree (`H1`..`H3`, `P`, `Table`/`THead`/`TR`/`TH` Scope=Column/`TBody`/`TD`,
//!   `L`/`LI`/`Lbl`/`LBody`, `Figure` with `/Alt`, decorative omitted from `Figure`, `Link` with `/Contents`).
//! - T32: Single format list across CLI `--export`, MCP `app_export_document`, and `PDF_STANDARDS`.
//! - T33: Missing title / language / alt text -> non-zero exit, unified `a11y.*` rule ID in stderr, no broken PDF left.
//! - T34: Same page count & extracted text as plain `--export pdf`.

use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_doc_model::sheet::{CellKind, CellValue, SheetCell};
use ibis_doc_model::{
    AltText, AutoShape, CellBorders, Emu, EmuRect, Fill, Geometry, Media, MediaFormat, MediaId,
    Picture, PlaceholderRef, Presentation, Shape, ShapeId, ShapeKind, SlidePlaceholder, Table,
    TableCell, TableRow, TableStyleOptions, TextBody, TextStyle,
};
use ibis_formats::document_types::PDF_STANDARDS;
use ibis_office_pdf::ibis_pdf::{PdfContainer, inspect_pdf_ua, inspect_pdf_ua_structure};

const PT_EMU: i64 = 12_700;

fn rect_pt(x: i64, y: i64, w: i64, h: i64) -> EmuRect {
    EmuRect::new(x * PT_EMU, y * PT_EMU, w * PT_EMU, h * PT_EMU)
}

const TINY_PNG_B64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

const TINY_PNG_BYTES: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0xDA, 0x63, 0xFC, 0xCF, 0xC0, 0x50,
    0x0F, 0x00, 0x04, 0x85, 0x01, 0x80, 0x84, 0xA9, 0x8C, 0x21, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tiny_png_bytes() -> Vec<u8> {
    TINY_PNG_BYTES.to_vec()
}

fn write_accessible_docx(path: &Path) {
    let md = format!(
        "---\ntitle: Accessible Quarterly Report\nlang: en-US\n---\n\n\
         # Executive Summary\n\n\
         ## Revenue Overview\n\n\
         ### Regional Breakdown\n\n\
         This paragraph summarizes annual growth with a descriptive [annual financial portal](https://example.com/report).\n\n\
         | Region | Revenue |\n\
         | --- | --- |\n\
         | North | 120 |\n\
         | South | 95 |\n\n\
         - First bullet item\n\
         - Second bullet item\n\n\
         1. First numbered step\n\
         2. Second numbered step\n\n\
         ![Quarterly sales bar chart](data:image/png;base64,{TINY_PNG_B64})\n\n\
         ![](data:image/png;base64,{TINY_PNG_B64})\n"
    );
    let docx_bytes =
        ibis_formats::markdown::import_markdown_to_docx_bytes(md.as_bytes()).expect("md -> docx");
    std::fs::write(path, docx_bytes).expect("write docx");
}

fn write_accessible_xlsx(path: &Path) {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Workbook).expect("blank xlsx");
    let mut opened = ibis_formats::save::open(blank).expect("open blank xlsx");
    {
        let pres = &mut opened.presentation;
        pres.properties.title = Some("Accessible Sales Workbook".into());
        pres.properties.language = Some("en-US".into());
        if let Some(wb) = pres.workbook.as_mut() {
            let wb = std::sync::Arc::make_mut(wb);
            wb.properties.title = Some("Accessible Sales Workbook".into());
            wb.properties.language = Some("en-US".into());
        }
        if let Some(slide) = pres.slides.first_mut()
            && let Some(shape) = slide.shapes.iter_mut().find(|s| matches!(s.kind, ShapeKind::Sheet(_)))
            && let ShapeKind::Sheet(sheet_arc) = &mut shape.kind
        {
            let sheet = std::sync::Arc::make_mut(sheet_arc);
            if sheet.styles.is_empty() {
                sheet.styles.push(Default::default());
            }
            let mk_cell = |row, column, text: &str, value: CellValue, kind: CellKind| SheetCell {
                row,
                column,
                value,
                text: text.into(),
                kind,
                formula: None,
                style: 0,
                phonetic: None,
                runs: None,
            };
            sheet.cells = vec![
                mk_cell(0, 0, "Region", CellValue::Text("Region".into()), CellKind::Text),
                mk_cell(0, 1, "Revenue", CellValue::Text("Revenue".into()), CellKind::Text),
                mk_cell(1, 0, "North", CellValue::Text("North".into()), CellKind::Text),
                mk_cell(1, 1, "120", CellValue::Number(120.0), CellKind::Number),
            ]
            .into();
        }
    }
    let bytes = opened
        .source
        .save(&opened.presentation, ibis_formats::save::SaveOptions::default())
        .expect("save xlsx");
    std::fs::write(path, bytes).expect("write xlsx");
}

fn write_accessible_pptx(path: &Path) {
    let blank = ibis_formats::blank_file(ibis_formats::Kind::Presentation).expect("blank pptx");
    let mut opened = ibis_formats::save::open(blank).expect("open blank pptx");
    {
        let pres: &mut Presentation = &mut opened.presentation;
        pres.properties.title = Some("Accessible Strategy Deck".into());
        pres.properties.language = Some("en-US".into());
        let media_id = MediaId(10);
        pres.media.push(Media {
            id: media_id,
            data: std::sync::Arc::from(tiny_png_bytes()),
            format: MediaFormat::Png,
        });
        let mut title_auto = AutoShape::new(Geometry::Rect, Fill::None, None);
        title_auto.text = Some(TextBody::plain("Annual Strategy Overview", TextStyle::default()));
        let title_shape = Shape::new(
            ShapeId(101),
            rect_pt(40, 30, 600, 60),
            ShapeKind::Auto(title_auto),
        );

        let mut body_auto = AutoShape::new(Geometry::Rect, Fill::None, None);
        body_auto.text = Some(TextBody::plain(
            "Key strategic priorities for the coming fiscal year.",
            TextStyle::default(),
        ));
        let body_shape = Shape::new(
            ShapeId(102),
            rect_pt(40, 110, 600, 80),
            ShapeKind::Auto(body_auto),
        );

        let mk_tcell = |t: &str| TableCell {
            text: TextBody::plain(t, TextStyle::default()),
            fill: Fill::None,
            borders: CellBorders::default(),
            column_span: 1,
            row_span: 1,
            merged: false,
        };
        let table_shape = Shape::new(
            ShapeId(103),
            rect_pt(40, 200, 400, 100),
            ShapeKind::Table(Box::new(Table {
                columns: vec![200 * PT_EMU as Emu, 200 * PT_EMU as Emu],
                rows: vec![
                    TableRow {
                        height: 30 * PT_EMU as Emu,
                        cells: vec![mk_tcell("Metric"), mk_tcell("Target")],
                        source: None,
                    },
                    TableRow {
                        height: 30 * PT_EMU as Emu,
                        cells: vec![mk_tcell("Uptime"), mk_tcell("99.9%")],
                        source: None,
                    },
                ],
                column_sources: Vec::new(),
                style_options: TableStyleOptions { first_row: true, ..Default::default() },
                style_id: None,
                right_to_left: false,
            })),
        );

        let mut pic = Picture::new(media_id);
        pic.alt_text = AltText {
            title: "Strategy Roadmap Diagram".into(),
            description: "Quarterly milestone timeline".into(),
        };
        let pic_shape = Shape::new(
            ShapeId(104),
            rect_pt(460, 200, 140, 100),
            ShapeKind::Picture(pic),
        );

        let mut dec_pic = Picture::new(media_id);
        dec_pic.decorative = true;
        let decorative_shape = Shape::new(
            ShapeId(105),
            rect_pt(40, 320, 560, 12),
            ShapeKind::Picture(dec_pic),
        );

        if let Some(slide) = pres.slides.first_mut() {
            slide.shapes = vec![title_shape, body_shape, table_shape, pic_shape, decorative_shape];
            slide.placeholders.insert(
                ShapeId(101),
                SlidePlaceholder {
                    placeholder: PlaceholderRef {
                        kind: Some("title".into()),
                        index: None,
                    },
                    own_frame: true,
                },
            );
            slide.shape_alt_texts.insert(
                ShapeId(104),
                AltText {
                    title: "Strategy Roadmap Diagram".into(),
                    description: "Quarterly milestone timeline".into(),
                },
            );
            slide.decorative_shapes.insert(ShapeId(105));
        }
    }
    let bytes = opened
        .source
        .save(&opened.presentation, ibis_formats::save::SaveOptions::default())
        .expect("save pptx");
    std::fs::write(path, bytes).expect("write pptx");
}

fn run_export(bin: &str, format: &str, input: &Path, out_dir: &Path) -> std::process::Output {
    Command::new(bin)
        .args([
            "--export",
            format,
            "--out-dir",
            out_dir.to_str().unwrap(),
            input.to_str().unwrap(),
        ])
        .output()
        .expect("spawn ibisOffice --export")
}

/// T30 + T31 + T32 + T34 + T38:
/// Exports accessible DOCX, XLSX, and PPTX via `--export pdf-ua-1` and `--export pdfa-2a`,
/// verifies 8/8 `--check pdf-ua`, 0 Matterhorn V2 violations, exact reading-order structure tree,
/// single format table consistency, and parity with plain `--export pdf`.
#[test]
fn issue417_t30_t31_t32_t34_pdf_ua_export_and_structure() {
    let bin = env!("CARGO_BIN_EXE_ibisOffice");
    let dir = repo_root().join("target/test-issue417-stage3-export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test dir");

    let docx_path = dir.join("accessible.docx");
    let xlsx_path = dir.join("accessible.xlsx");
    let pptx_path = dir.join("accessible.pptx");
    write_accessible_docx(&docx_path);
    write_accessible_xlsx(&xlsx_path);
    write_accessible_pptx(&pptx_path);

    // T30: DOCX, XLSX, PPTX x (pdf-ua-1, pdfa-2a) -> 8/8 check + 0 Matterhorn V2 violations
    for (screen, input) in [
        ("docx", docx_path.as_path()),
        ("xlsx", xlsx_path.as_path()),
        ("pptx", pptx_path.as_path()),
    ] {
        for format in ["pdf-ua-1", "pdfa-2a"] {
            let out_dir = dir.join(format!("{screen}-{format}"));
            std::fs::create_dir_all(&out_dir).unwrap();
            let out = run_export(bin, format, input, &out_dir);
            assert_eq!(
                out.status.code(),
                Some(0),
                "T30 {screen} --export {format} failed: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let pdf_path = out_dir.join("accessible.pdf");
            assert!(pdf_path.exists(), "T30 {screen} {format}: output PDF must exist");

            // CLI `--check pdf-ua` must exit 0 (8/8 pass)
            let chk = Command::new(bin)
                .args(["--check", "pdf-ua", pdf_path.to_str().unwrap()])
                .output()
                .expect("run --check pdf-ua");
            assert_eq!(
                chk.status.code(),
                Some(0),
                "T30 {screen} {format}: --check pdf-ua must exit 0; stdout={} stderr={}",
                String::from_utf8_lossy(&chk.stdout),
                String::from_utf8_lossy(&chk.stderr)
            );

            // Deep Matterhorn Protocol 1.1 V2 structure inspection -> 0 violations
            let pdf_bytes = std::fs::read(&pdf_path).expect("read exported pdf");
            let structure = inspect_pdf_ua_structure(&pdf_bytes)
                .unwrap_or_else(|e| panic!("T30 {screen} {format} structure inspect error: {e}"));
            assert!(
                structure.is_compliant(),
                "T30 {screen} {format}: Matterhorn V2 violations: {:?} (roles={:?})",
                structure.violations,
                structure.roles
            );
            assert_eq!(structure.untagged_content_ops, 0, "T30 {screen} {format}: 0 untagged content ops");
            assert_eq!(structure.figures_missing_alt, 0, "T30 {screen} {format}: 0 figures missing /Alt");
            assert_eq!(structure.figures_missing_bbox, 0, "T30 {screen} {format}: 0 figures missing /Layout /BBox");
            assert_eq!(
                structure.inline_elems_under_document, 0,
                "T30 {screen} {format}: 0 inline elements directly under Document/Sect"
            );
            assert_eq!(structure.empty_figure_tags, 0, "T30 {screen} {format}: 0 empty Figure MCIDs");
            assert_eq!(
                structure.text_roles_with_image_only, 0,
                "T30 {screen} {format}: 0 text roles bound to image-only MCIDs"
            );
            assert_eq!(
                structure.heading_title_mismatches, 0,
                "T30 {screen} {format}: 0 heading /T vs MCID text mismatches"
            );
            assert_eq!(structure.th_missing_scope, 0, "T30 {screen} {format}: 0 TH missing /Scope");
            assert_eq!(structure.heading_level_skips, 0, "T30 {screen} {format}: 0 heading skips");
            assert_eq!(structure.links_missing_contents, 0, "T30 {screen} {format}: 0 links missing /Contents");

            if format == "pdfa-2a" {
                let raw_str = String::from_utf8_lossy(&pdf_bytes);
                assert!(
                    raw_str.contains("pdfaid:part") && raw_str.contains("pdfuaid:part"),
                    "P5 {screen} pdfa-2a must contain both pdfaid and pdfuaid XMP identifiers"
                );
            }
        }
    }

    // T31 + W4: Verify exact logical reading-order structure tree & 1:1 MCID content on DOCX pdf-ua-1
    let docx_ua_bytes = std::fs::read(dir.join("docx-pdf-ua-1/accessible.pdf")).unwrap();
    let docx_struct = inspect_pdf_ua_structure(&docx_ua_bytes).unwrap();
    let roles = &docx_struct.roles;
    let pos_of = |tag: &str| {
        roles
            .iter()
            .position(|r| r == tag)
            .unwrap_or_else(|| panic!("T31 DOCX missing tag {tag} in {roles:?}"))
    };
    assert!(pos_of("H1") < pos_of("H2"), "T31: H1 before H2: {roles:?}");
    assert!(pos_of("H2") < pos_of("H3"), "T31: H2 before H3: {roles:?}");
    assert!(pos_of("H3") < pos_of("P"), "T31: H3 before P: {roles:?}");
    assert!(pos_of("P") < pos_of("Link"), "W4: Link nested inside/after P: {roles:?}");
    assert!(pos_of("P") < pos_of("Table"), "T31: P before Table: {roles:?}");
    assert!(pos_of("THead") < pos_of("TBody"), "T31: THead before TBody: {roles:?}");
    assert!(roles.iter().any(|r| r == "TH"), "T31: Table has TH");
    assert!(roles.iter().any(|r| r == "TD"), "T31: Table has TD");
    assert!(pos_of("Table") < pos_of("L"), "T31: Table before List: {roles:?}");
    assert!(roles.iter().any(|r| r == "LI"), "T31: List has LI");
    assert!(roles.iter().any(|r| r == "Lbl"), "T31: List has Lbl");
    assert!(roles.iter().any(|r| r == "LBody"), "T31: List has LBody");
    assert!(pos_of("L") < pos_of("Figure"), "T31: List before Figure: {roles:?}");
    // Exactly 1 Figure tag (decorative empty-alt image MUST be excluded from Figure tags and painted as /Artifact!)
    assert_eq!(
        roles.iter().filter(|r| r.as_str() == "Figure").count(),
        1,
        "T31: decorative image must NOT emit a Figure tag: {roles:?}"
    );
    assert!(
        docx_struct.artifact_do_ops >= 1,
        "W4 DOCX: decorative image must be emitted inside /Artifact (artifact_do_ops={})",
        docx_struct.artifact_do_ops
    );
    let docx_role_texts = |role: &str| -> Vec<String> {
        docx_struct
            .struct_nodes
            .iter()
            .filter(|n| n.role == role)
            .map(|n| n.text.trim().to_string())
            .collect()
    };
    assert_eq!(docx_role_texts("H1"), vec!["Executive Summary"]);
    assert_eq!(docx_role_texts("H2"), vec!["Revenue Overview"]);
    assert_eq!(docx_role_texts("H3"), vec!["Regional Breakdown"]);
    assert_eq!(docx_role_texts("TH"), vec!["Region", "Revenue"]);
    assert_eq!(docx_role_texts("TD"), vec!["North", "120", "South", "95"]);
    assert_eq!(docx_role_texts("Lbl"), vec!["●", "●", "1.", "2."]);
    assert_eq!(
        docx_role_texts("LBody"),
        vec![
            "First bullet item",
            "Second bullet item",
            "First numbered step",
            "Second numbered step",
        ]
    );
    let docx_link = docx_struct
        .struct_nodes
        .iter()
        .find(|n| n.role == "Link")
        .expect("T31 DOCX: Link node must exist");
    assert_eq!(docx_link.parent_role.as_deref(), Some("P"), "W4 DOCX: Link must be nested inside P");
    assert!(docx_link.has_objr, "W4 DOCX: Link must own OBJR annotation");
    assert_eq!(
        docx_link.text.trim(),
        "annual financial portal",
        "W4 DOCX: Link must wrap exact hyperlink text MCID"
    );
    let docx_fig = docx_struct
        .struct_nodes
        .iter()
        .find(|n| n.role == "Figure")
        .expect("T31 DOCX: Figure node must exist");
    assert_eq!(docx_fig.alt.as_deref(), Some("Quarterly sales bar chart"));
    assert!(docx_fig.has_bbox, "W4 DOCX: Figure must carry /Layout /BBox");
    assert_eq!(docx_fig.do_ops, 1, "W4 DOCX: Figure must own the exact image Do MCID");

    // T31 + W4 XLSX: Table(TH/TD) exact 1:1 cell text binding (no un-painted H1 shift)
    let xlsx_ua_bytes = std::fs::read(dir.join("xlsx-pdf-ua-1/accessible.pdf")).unwrap();
    let xlsx_struct = inspect_pdf_ua_structure(&xlsx_ua_bytes).unwrap();
    let xlsx_role_texts = |role: &str| -> Vec<String> {
        xlsx_struct
            .struct_nodes
            .iter()
            .filter(|n| n.role == role)
            .map(|n| n.text.trim().to_string())
            .collect()
    };
    assert_eq!(xlsx_role_texts("TH"), vec!["Region", "Revenue"]);
    assert_eq!(xlsx_role_texts("TD"), vec!["North", "120"]);

    // T31 + W4 PPTX: Section -> H1 -> P -> Table(THead/TH/TBody/TD) -> 1 Figure with BBox+Do (decorative -> /Artifact)
    let pptx_ua_bytes = std::fs::read(dir.join("pptx-pdf-ua-1/accessible.pdf")).unwrap();
    let pptx_struct = inspect_pdf_ua_structure(&pptx_ua_bytes).unwrap();
    assert!(pptx_struct.roles.iter().any(|r| r == "Sect"));
    assert!(pptx_struct.roles.iter().any(|r| r == "H1"));
    assert!(pptx_struct.roles.iter().any(|r| r == "Table"));
    assert_eq!(
        pptx_struct.roles.iter().filter(|r| r.as_str() == "Figure").count(),
        1,
        "T31 PPTX: decorative picture must NOT emit a Figure tag: {:?}",
        pptx_struct.roles
    );
    assert!(
        pptx_struct.artifact_do_ops >= 1,
        "W4 PPTX: decorative picture must be emitted inside /Artifact (artifact_do_ops={})",
        pptx_struct.artifact_do_ops
    );
    let pptx_role_texts = |role: &str| -> Vec<String> {
        pptx_struct
            .struct_nodes
            .iter()
            .filter(|n| n.role == role)
            .map(|n| n.text.trim().to_string())
            .collect()
    };
    assert_eq!(pptx_role_texts("H1"), vec!["Annual Strategy Overview"]);
    assert_eq!(
        pptx_role_texts("P"),
        vec!["Key strategic priorities for the coming fiscal year."]
    );
    assert_eq!(pptx_role_texts("TH"), vec!["Metric", "Target"]);
    assert_eq!(pptx_role_texts("TD"), vec!["Uptime", "99.9%"]);
    let pptx_fig = pptx_struct
        .struct_nodes
        .iter()
        .find(|n| n.role == "Figure")
        .expect("T31 PPTX: Figure node must exist");
    assert_eq!(pptx_fig.alt.as_deref(), Some("Quarterly milestone timeline"));
    assert!(pptx_fig.has_bbox, "W4 PPTX: Figure must carry /Layout /BBox");
    assert_eq!(pptx_fig.do_ops, 1, "W4 PPTX: Figure must own the exact image Do MCID");

    // T32: Single format list consistency across PDF_STANDARDS, MCP EXPORT_FORMATS, and CLI help
    for std_name in PDF_STANDARDS {
        assert!(
            ibis_doc_service::tools_app::EXPORT_FORMATS.contains(&std_name),
            "T32: MCP EXPORT_FORMATS must include {std_name}"
        );
        assert!(
            ibis_formats::document_types::CLI_EXPORT_FORMATS_HELP.contains(std_name),
            "T32: CLI_EXPORT_FORMATS_HELP must include {std_name}"
        );
    }

    // T32 (live MCP): app_export_document with "pdf-ua-1" and "pdfa-2a" produces compliant PDFs
    {
        use ibis_doc_service::{Limits, Service};
        use serde_json::json;
        let canon = dir.canonicalize().expect("canonicalize test dir");
        let mut svc = Service::new(std::slice::from_ref(&canon), false, Limits::default());
        svc.set_exporter(Some(PathBuf::from(bin)));
        let doc_id = svc
            .call("app_open_document", &json!({ "path": canon.join("accessible.docx").to_string_lossy() }))
            .expect("mcp open docx")["document_id"]
            .as_str()
            .unwrap()
            .to_string();
        for format in ["pdf-ua-1", "pdfa-2a"] {
            let mcp_out = canon.join(format!("mcp-{format}.pdf"));
            svc.call(
                "app_export_document",
                &json!({
                    "document_id": doc_id,
                    "format": format,
                    "path": mcp_out.to_string_lossy(),
                    "overwrite": true,
                }),
            )
            .unwrap_or_else(|e| panic!("T32 MCP app_export_document {format} failed: {e:?}"));
            let bytes = std::fs::read(&mcp_out).expect("read mcp exported pdf");
            let report = inspect_pdf_ua_structure(&bytes).expect("inspect mcp pdf-ua");
            assert!(
                report.is_compliant(),
                "T32 MCP {format}: expected 0 Matterhorn violations, got {:?}",
                report.violations
            );
        }
        let _ = svc.call("app_close_document", &json!({ "document_id": doc_id }));
    }

    // T34: Plain `pdf` vs `pdf-ua-1` have identical page count and extracted text
    let plain_dir = dir.join("docx-plain-pdf");
    std::fs::create_dir_all(&plain_dir).unwrap();
    let exp_plain = run_export(bin, "pdf", &docx_path, &plain_dir);
    assert_eq!(exp_plain.status.code(), Some(0));
    let plain_pdf = plain_dir.join("accessible.pdf");
    let plain_bytes = std::fs::read(&plain_pdf).unwrap();

    let page_count_of = |bytes: &[u8]| -> i64 {
        let mut c = PdfContainer::from_bytes(bytes.to_vec()).unwrap();
        let (_, cat) = c.catalog().unwrap();
        cat.get(b"Pages")
            .and_then(|o| c.deref(o).ok())
            .and_then(|o| o.as_dict().and_then(|d| d.get_int(b"Count")))
            .unwrap_or(0)
    };
    assert_eq!(
        page_count_of(&plain_bytes),
        page_count_of(&docx_ua_bytes),
        "T34: page count must match plain PDF"
    );

    let txt_of = |pdf: &Path, sub: &str| -> String {
        let td = dir.join(sub);
        std::fs::create_dir_all(&td).unwrap();
        let out = run_export(bin, "txt", pdf, &td);
        assert_eq!(out.status.code(), Some(0), "export txt {sub}: {}", String::from_utf8_lossy(&out.stderr));
        std::fs::read_to_string(td.join("accessible.txt")).unwrap()
    };
    let plain_text = txt_of(&plain_pdf, "docx-plain-txt");
    let ua_text = txt_of(&dir.join("docx-pdf-ua-1/accessible.pdf"), "docx-ua-txt");
    assert!(!plain_text.trim().is_empty(), "T34: plain PDF has text");
    // Normalize symbol-font PUA bullet U+F06C in plain PDF to standard Unicode ● (PDF/UA-1 maps PUA bullets to standard Unicode).
    let normalized_plain = plain_text.replace('\u{f06c}', "●");
    assert_eq!(normalized_plain, ua_text, "T34: extracted page text must match plain PDF");

    // Basic inspect_pdf_ua also passes 8/8 directly
    let basic = inspect_pdf_ua(&docx_ua_bytes).unwrap();
    assert!(basic.all_passed());

    let _ = std::fs::remove_dir_all(&dir);
}

/// T33 (P4 / D12): Documents missing title, language, or image alt text MUST fail `--export pdf-ua-1`
/// with non-zero exit code, unified `a11y.*` rule IDs in stderr, and leave NO broken PDF on disk.
#[test]
fn issue417_t33_cannot_meet_pdf_ua() {
    let bin = env!("CARGO_BIN_EXE_ibisOffice");
    let dir = repo_root().join("target/test-issue417-stage3-t33");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test dir");

    // 1. Missing title
    let no_title_docx = dir.join("no_title.docx");
    let md_no_title = "---\nlang: en-US\n---\n\n# Heading\n\nBody text.\n";
    std::fs::write(
        &no_title_docx,
        ibis_formats::markdown::import_markdown_to_docx_bytes(md_no_title.as_bytes()).unwrap(),
    )
    .unwrap();

    // 2. Missing language
    let no_lang_docx = dir.join("no_lang.docx");
    let md_no_lang = "---\ntitle: Untitled Lang\n---\n\n# Heading\n\nBody text.\n";
    std::fs::write(
        &no_lang_docx,
        ibis_formats::markdown::import_markdown_to_docx_bytes(md_no_lang.as_bytes()).unwrap(),
    )
    .unwrap();

    // 3. Missing image alt text (build DOCX with non-decorative picture that has empty alt_text)
    let no_alt_docx = dir.join("no_alt.docx");
    {
        let base_md = format!(
            "---\ntitle: Has Title\nlang: en-US\n---\n\n# Heading\n\n![temp](data:image/png;base64,{TINY_PNG_B64})\n"
        );
        let base = ibis_formats::markdown::import_markdown_to_docx_bytes(base_md.as_bytes()).unwrap();
        let mut opened = ibis_formats::save::open(base).unwrap();
        let flow = std::sync::Arc::make_mut(opened.presentation.flow.as_mut().unwrap());
        for b in &mut flow.body {
            if let ibis_doc_model::Block::Paragraph(p) = b {
                for r in &mut p.runs {
                    if let ibis_doc_model::FlowRunKind::Picture { look, .. } = &mut r.kind {
                        look.alt_text.title.clear();
                        look.alt_text.description.clear();
                        look.decorative = false;
                    }
                }
            }
        }
        let saved = opened
            .source
            .save(&opened.presentation, ibis_formats::save::SaveOptions::default())
            .unwrap();
        std::fs::write(&no_alt_docx, saved).unwrap();
    }

    for (label, input, expected_rule) in [
        ("missing-title", no_title_docx.as_path(), "a11y.missing-document-title"),
        ("missing-lang", no_lang_docx.as_path(), "a11y.missing-document-language"),
        ("missing-alt", no_alt_docx.as_path(), "a11y.missing-alt-text"),
    ] {
        let out_dir = dir.join(format!("out-{label}"));
        std::fs::create_dir_all(&out_dir).unwrap();
        let out = run_export(bin, "pdf-ua-1", input, &out_dir);
        assert_ne!(
            out.status.code(),
            Some(0),
            "T33 {label}: must exit non-zero"
        );
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains(expected_rule),
            "T33 {label}: stderr must report unified rule id `{expected_rule}`, got: {stderr}"
        );
        // Zero broken PDFs left in out_dir
        let leftover: Vec<_> = std::fs::read_dir(&out_dir)
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert!(
            leftover.is_empty(),
            "T33 {label}: must leave no partial/broken PDF file on disk: {leftover:?}"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
