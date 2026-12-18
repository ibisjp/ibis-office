// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0160 integration tests (tasks/doc/test-design/K0160-youtube-mcp-6items.md):
//! T01/T03 (xlsx & docx pie/doughnut varyColors=1 without series solidFill),
//! T06/T08/T09 (MCP header/footer dynamic PAGE & NUMPAGES fields),
//! T11/T12/T13 (MCP lines_per_page / chars_per_line docGrid),
//! T16/T17/T18/T20 (0-slide .pptx open, save, add slide, corrupt rejection),
//! T23 (end-to-end app_add_document flow across xlsx/docx/pptx).

use std::path::{Path, PathBuf};

use ibis_doc_service::{Limits, Service};
use ibis_formats::ibis_ooxml::Package;
use ibis_formats::Kind;
use serde_json::{Value, json};

fn sandbox(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/doc-service-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

struct T {
    s: Service,
    dir: PathBuf,
}

impl T {
    fn new(name: &str) -> Self {
        let dir = sandbox(name);
        Self { s: Service::new(&[dir.clone()], false, Limits::default()), dir }
    }

    fn call(&mut self, tool: &str, args: Value) -> Value {
        self.s.call(tool, &args).unwrap_or_else(|e| panic!("{tool} failed: {e}"))
    }

    fn err(&mut self, tool: &str, args: Value) -> String {
        self.s.call(tool, &args).expect_err(&format!("{tool} expected error")).code.to_string()
    }

    fn save(&mut self, id: &str, file: &str) -> PathBuf {
        let path = self.dir.join(file);
        self.call("app_save_document", json!({ "document_id": id, "path": path.to_string_lossy(), "overwrite": true }));
        path
    }

    fn open(&mut self, path: &Path) -> String {
        self.call("app_open_document", json!({ "path": path.to_string_lossy() }))["document_id"]
            .as_str()
            .unwrap()
            .to_string()
    }
}

fn read_zip_text(path: &Path, part: &str) -> String {
    let bytes = std::fs::read(path).unwrap();
    let pkg = Package::open(bytes).unwrap();
    String::from_utf8(pkg.read(part).unwrap().to_vec()).unwrap()
}

/// Build a valid 0-slide `.pptx` from the blank presentation template:
/// `omit_sld_id_lst == false`: `<p:sldIdLst/>` empty element;
/// `omit_sld_id_lst == true`: `<p:sldIdLst>` element removed completely.
fn make_zero_slide_pptx(omit_sld_id_lst: bool) -> Vec<u8> {
    let blank = ibis_formats::blank_file(Kind::Presentation).unwrap();
    let mut pkg = Package::open(blank).unwrap();
    let pres_xml = pkg.xml_mut("ppt/presentation.xml").unwrap();
    let root = pres_xml.root_element().unwrap();
    if let Some(list) = pres_xml.child(root, "sldIdLst") {
        if omit_sld_id_lst {
            pres_xml.detach(list);
        } else {
            let children: Vec<_> = pres_xml.children_named(list, "sldId").collect();
            for c in children {
                pres_xml.detach(c);
            }
        }
    }
    // Remove slide1 relationship from presentation.xml.rels and slide1 part itself.
    let rels_xml = pkg.xml_mut("ppt/_rels/presentation.xml.rels").unwrap();
    let rroot = rels_xml.root_element().unwrap();
    let slide_rels: Vec<_> = rels_xml
        .elements(rroot)
        .filter(|&e| rels_xml.attr(e, "Type").is_some_and(|t| t.ends_with("/slide")))
        .collect();
    for r in slide_rels {
        rels_xml.detach(r);
    }
    pkg.remove("ppt/slides/slide1.xml");
    pkg.remove("ppt/slides/_rels/slide1.xml.rels");
    // Remove slide1 override from [Content_Types].xml.
    let ct_xml = pkg.xml_mut("[Content_Types].xml").unwrap();
    let ct_root = ct_xml.root_element().unwrap();
    let overrides: Vec<_> = ct_xml
        .elements(ct_root)
        .filter(|&e| ct_xml.attr(e, "PartName").is_some_and(|p| p.contains("/slides/slide")))
        .collect();
    for o in overrides {
        ct_xml.detach(o);
    }
    pkg.save(Default::default()).unwrap()
}

/// T01 & T03: xlsx pie/doughnut charts write `<c:varyColors val="1"/>` and NO series `<c:spPr><a:solidFill>`,
/// while non-varyColors charts (`column`, `bar`, `line`, `area`, `scatter`, `radar`) still get theme accent colours.
#[test]
fn k0160_t01_t03_xlsx_pie_no_series_solid_fill_and_other_charts_keep_accents() {
    let mut t = T::new("k0160_t01_t03");

    for kind in ["pie", "doughnut"] {
        let id = t.call("app_add_document", json!({ "kind": "xlsx" }))["document_id"].as_str().unwrap().to_string();
        let sheet = t.call("xlsx_list_sheets", json!({ "document_id": id }))["sheets"][0]["name"].as_str().unwrap().to_string();
        t.call("xlsx_set_cells", json!({
            "document_id": id,
            "sheet": sheet,
            "range": "A1:B5",
            "values": [["Category", "Value"], ["A", 40], ["B", 30], ["C", 20], ["D", 10]]
        }));
        t.call("xlsx_insert_chart", json!({
            "document_id": id,
            "sheet": sheet,
            "kind": kind,
            "data_range": "A1:B5",
            "title": format!("Test {kind}")
        }));
        let out = t.save(&id, &format!("t01_{kind}.xlsx"));
        let xml = read_zip_text(&out, "xl/charts/chart1.xml");
        assert!(xml.contains("<c:varyColors val=\"1\""), "{kind}: expected varyColors=1 in {xml}");
        // Inspect the <c:ser>...</c:ser> block directly: must NOT contain <c:spPr><a:solidFill>.
        let ser_start = xml.find("<c:ser>").expect("c:ser present");
        let ser_end = xml[ser_start..].find("</c:ser>").expect("c:ser closed") + ser_start;
        let ser_xml = &xml[ser_start..ser_end];
        assert!(!ser_xml.contains("<a:solidFill"), "{kind}: <c:ser> must NOT contain series solidFill: {ser_xml}");
        t.call("app_close_document", json!({ "document_id": id }));
    }

    // Also verify docx_insert_chart(kind="pie") does not write series solidFill (R4).
    {
        let id = t.call("app_add_document", json!({ "kind": "docx" }))["document_id"].as_str().unwrap().to_string();
        t.call("docx_insert_chart", json!({
            "document_id": id,
            "at": { "paragraph": 0, "offset": 0 },
            "kind": "pie",
            "data": [["Category", "Share"], ["A", 40], ["B", 30], ["C", 20], ["D", 10]]
        }));
        let out = t.save(&id, "t01_docx_pie.docx");
        let xml = read_zip_text(&out, "word/charts/chart1.xml");
        assert!(xml.contains("<c:varyColors val=\"1\""), "docx pie: varyColors=1 expected");
        let ser_start = xml.find("<c:ser>").expect("docx pie c:ser");
        let ser_end = xml[ser_start..].find("</c:ser>").unwrap() + ser_start;
        assert!(!xml[ser_start..ser_end].contains("<a:solidFill"), "docx pie must not write series solidFill");
        t.call("app_close_document", json!({ "document_id": id }));
    }

    // T03: non-varyColors multi-series charts keep theme accent colours.
    for kind in ["column", "bar", "line", "area", "scatter", "radar"] {
        let id = t.call("app_add_document", json!({ "kind": "xlsx" }))["document_id"].as_str().unwrap().to_string();
        let sheet = t.call("xlsx_list_sheets", json!({ "document_id": id }))["sheets"][0]["name"].as_str().unwrap().to_string();
        let rows = if kind == "scatter" {
            json!([["X", "S1", "S2"], [1, 10, 20], [2, 30, 40], [3, 25, 35]])
        } else {
            json!([["Cat", "S1", "S2"], ["Q1", 10, 20], ["Q2", 30, 40], ["Q3", 25, 35]])
        };
        t.call("xlsx_set_cells", json!({
            "document_id": id,
            "sheet": sheet,
            "range": "A1:C4",
            "values": rows
        }));
        t.call("xlsx_insert_chart", json!({
            "document_id": id,
            "sheet": sheet,
            "kind": kind,
            "data_range": "A1:C4"
        }));
        let out = t.save(&id, &format!("t03_{kind}.xlsx"));
        let opened = ibis_formats::open(std::fs::read(&out).unwrap()).unwrap();
        let chart = opened.presentation.slides[0]
            .shapes
            .iter()
            .find_map(|s| if let ibis_doc_model::ShapeKind::Chart(c) = &s.kind { Some(c) } else { None })
            .expect("chart round-tripped");
        let series: Vec<_> = chart.groups.iter().flat_map(|g| &g.series).collect();
        assert_eq!(series.len(), 2, "{kind}: 2 series expected");
        if matches!(kind, "column" | "bar" | "area") {
            assert_ne!(series[0].fill, series[1].fill, "{kind}: distinct series fills expected");
        } else if kind == "scatter" {
            assert_ne!(
                series[0].marker.as_ref().map(|m| &m.fill),
                series[1].marker.as_ref().map(|m| &m.fill),
                "{kind}: distinct series marker fills expected"
            );
        } else {
            assert_ne!(
                series[0].stroke.as_ref().map(|s| s.color),
                series[1].stroke.as_ref().map(|s| s.color),
                "{kind}: distinct series stroke colours expected"
            );
        }
        t.call("app_close_document", json!({ "document_id": id }));
    }
}

/// T06, T08, T09: MCP header/footer dynamic PAGE & NUMPAGES fields, backward compatibility, Undo, and validation.
#[test]
fn k0160_t06_t08_t09_mcp_header_footer_page_numbers() {
    let mut t = T::new("k0160_t06_t08_t09");
    let id = t.call("app_add_document", json!({ "kind": "docx" }))["document_id"].as_str().unwrap().to_string();

    // T06: Set header with text + PAGE and footer with "Page " + PAGE + " / " + NUMPAGES, centered.
    t.call("docx_set_header", json!({
        "document_id": id,
        "parts": [{ "text": "HDR-P" }, { "field": "page" }],
        "alignment": "right"
    }));
    t.call("docx_set_footer", json!({
        "document_id": id,
        "parts": [{ "text": "Page " }, { "field": "page" }, { "text": " / " }, { "field": "numpages" }],
        "alignment": "center"
    }));

    // R8: read back with docx_get_page_setup.
    let setup = t.call("docx_get_page_setup", json!({ "document_id": id }));
    assert_eq!(setup["sections"][0]["header_parts"], json!([{ "text": "HDR-P" }, { "field": "page" }]));
    assert_eq!(
        setup["sections"][0]["footer_parts"],
        json!([{ "text": "Page " }, { "field": "page" }, { "text": " / " }, { "field": "numpages" }])
    );

    // Save and inspect XML for dynamic PAGE & NUMPAGES fields (build 3 pages via docx_insert_page_break for T07/T10).
    t.call("docx_insert_text", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 0 }, "text": "Page 1 body" }));
    t.call("docx_insert_page_break", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 11 } }));
    t.call("docx_insert_text", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 12 }, "text": "Page 2 body" }));
    t.call("docx_insert_page_break", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 23 } }));
    t.call("docx_insert_text", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 24 }, "text": "Page 3 body" }));
    let out = t.save(&id, "t06_hf_3pages.docx");
    let header_xml = read_zip_text(&out, "word/header1.xml");
    let footer_xml = read_zip_text(&out, "word/footer1.xml");
    assert!(header_xml.contains("PAGE") && header_xml.contains("fldChar"), "header1.xml missing PAGE field: {header_xml}");
    assert!(footer_xml.contains("PAGE") && footer_xml.contains("NUMPAGES") && footer_xml.contains("fldChar"), "footer1.xml missing PAGE/NUMPAGES: {footer_xml}");
    assert!(footer_xml.contains("w:jc w:val=\"center\""), "footer alignment center expected: {footer_xml}");

    // Reopen and read back.
    let id2 = t.open(&out);
    let setup2 = t.call("docx_get_page_setup", json!({ "document_id": id2 }));
    assert_eq!(setup2["sections"][0]["header_parts"], json!([{ "text": "HDR-P" }, { "field": "page" }]));
    assert_eq!(
        setup2["sections"][0]["footer_parts"],
        json!([{ "text": "Page " }, { "field": "page" }, { "text": " / " }, { "field": "numpages" }])
    );
    t.call("app_close_document", json!({ "document_id": id2 }));

    // T08: Backward-compatible plain text set, overwrite, Undo 1 step, and body/header/footer docx_insert_page_number.
    t.call("docx_set_footer", json!({ "document_id": id, "text": "Plain Footer" }));
    assert_eq!(t.call("docx_get_page_setup", json!({ "document_id": id }))["sections"][0]["footer"], "Plain Footer");
    t.call("app_undo_document", json!({ "document_id": id }));
    assert_eq!(
        t.call("docx_get_page_setup", json!({ "document_id": id }))["sections"][0]["footer_parts"],
        json!([{ "text": "Page " }, { "field": "page" }, { "text": " / " }, { "field": "numpages" }])
    );
    // Clear via empty parts, then use page_number: true shorthand.
    t.call("docx_set_footer", json!({ "document_id": id, "parts": [] }));
    assert_eq!(t.call("docx_get_page_setup", json!({ "document_id": id }))["sections"][0]["footer_parts"], json!([]));
    t.call("docx_set_footer", json!({ "document_id": id, "page_number": true, "alignment": "center" }));
    assert_eq!(t.call("docx_get_page_setup", json!({ "document_id": id }))["sections"][0]["footer_parts"], json!([{ "field": "page" }]));
    // Clear via text: "" then insert via docx_insert_page_number(target="footer").
    t.call("docx_set_footer", json!({ "document_id": id, "text": "" }));
    t.call("docx_insert_page_number", json!({ "document_id": id, "target": "footer", "alignment": "right" }));
    assert_eq!(t.call("docx_get_page_setup", json!({ "document_id": id }))["sections"][0]["footer_parts"], json!([{ "field": "page" }]));
    // Body target still works as before.
    t.call("docx_insert_page_number", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 0 } }));

    // T09: Invalid argument checks.
    assert_eq!(t.err("docx_set_footer", json!({ "document_id": id })), "invalid_argument");
    assert_eq!(t.err("docx_set_footer", json!({ "document_id": id, "text": "a", "parts": [{ "field": "page" }] })), "invalid_argument");
    assert_eq!(t.err("docx_set_footer", json!({ "document_id": id, "parts": [{ "field": "bogus" }] })), "invalid_argument");
    assert_eq!(t.err("docx_set_footer", json!({ "document_id": id, "parts": [{ "text": "a\nb" }] })), "invalid_argument");
    assert_eq!(t.err("docx_set_footer", json!({ "document_id": id, "text": "ok", "alignment": "justify" })), "invalid_argument");
    assert_eq!(t.err("docx_insert_page_number", json!({ "document_id": id, "target": "bogus" })), "invalid_argument");
    assert_eq!(t.err("docx_insert_page_number", json!({ "document_id": id, "target": "footer", "at": { "paragraph": 0, "offset": 0 } })), "invalid_argument");
    assert_eq!(t.err("docx_insert_page_number", json!({ "document_id": id, "at": { "paragraph": 0, "offset": 0 }, "alignment": "center" })), "invalid_argument");
    t.call("app_close_document", json!({ "document_id": id, "discard": true }));
}

/// T11, T12 (MCP math & roundtrip), T13: lines_per_page & chars_per_line in docx_set_page_setup.
#[test]
fn k0160_t11_t12_t13_mcp_lines_per_page_and_validation() {
    let mut t = T::new("k0160_t11_t12_t13");
    let id = t.call("app_add_document", json!({ "kind": "docx" }))["document_id"].as_str().unwrap().to_string();

    // A4 landscape, 20mm margins (56.6929 pt), 20 lines -> floor(9637 / 20) = 481 twips = 24.05 pt.
    let margin_20mm_pt = 20.0 * 72.0 / 25.4;
    t.call("docx_set_page_setup", json!({
        "document_id": id,
        "paper": "a4",
        "orientation": "landscape",
        "margins": { "top": margin_20mm_pt, "bottom": margin_20mm_pt, "left": margin_20mm_pt, "right": margin_20mm_pt },
        "grid": { "lines_per_page": 20 }
    }));
    let setup = t.call("docx_get_page_setup", json!({ "document_id": id }));
    assert_eq!(setup["sections"][0]["grid"]["type"], "lines");
    let lp = setup["sections"][0]["grid"]["line_pitch"].as_f64().unwrap();
    assert!((lp - 24.05).abs() < 0.01, "A4 landscape 20mm 20 lines -> 481 twips = 24.05 pt, got {lp}");

    // Save and reopen roundtrip preserves line_pitch & docGrid type.
    let out = t.save(&id, "t13_grid.docx");
    let id2 = t.open(&out);
    let setup2 = t.call("docx_get_page_setup", json!({ "document_id": id2 }));
    assert_eq!(setup2["sections"][0]["grid"]["type"], "lines");
    assert!((setup2["sections"][0]["grid"]["line_pitch"].as_f64().unwrap() - 24.05).abs() < 0.01);
    t.call("app_close_document", json!({ "document_id": id2 }));

    // Vertical writing (tbRl), A4 landscape, 20mm margins, 20 lines -> floor(14570 / 20) = 728 twips = 36.4 pt.
    t.call("docx_set_page_setup", json!({
        "document_id": id,
        "text_direction": "vertical",
        "grid": { "lines_per_page": 20, "chars_per_line": 20 }
    }));
    let setup_v = t.call("docx_get_page_setup", json!({ "document_id": id }));
    assert_eq!(setup_v["sections"][0]["grid"]["type"], "lines_and_chars");
    let lp_v = setup_v["sections"][0]["grid"]["line_pitch"].as_f64().unwrap();
    assert!((lp_v - 36.4).abs() < 0.01, "A4 landscape vertical 20mm 20 lines -> 728 twips = 36.4 pt, got {lp_v}");
    assert!(setup_v["sections"][0]["grid"]["char_space"].as_f64().is_some());

    // T13 validation: conflicts & out-of-range values rejected.
    assert_eq!(
        t.err("docx_set_page_setup", json!({ "document_id": id, "grid": { "lines_per_page": 20, "line_pitch": 20.0 } })),
        "invalid_argument"
    );
    assert_eq!(
        t.err("docx_set_page_setup", json!({ "document_id": id, "grid": { "chars_per_line": 40, "char_space": 1.0 } })),
        "invalid_argument"
    );
    for bad in [0, -5, 201, 500] {
        assert_eq!(
            t.err("docx_set_page_setup", json!({ "document_id": id, "grid": { "lines_per_page": bad } })),
            "invalid_argument",
            "lines_per_page={bad} must be rejected"
        );
    }
    t.call("app_close_document", json!({ "document_id": id, "discard": true }));

    // T15 fixtures: A4 landscape, A4 portrait, and vertical (tbRl) 20-line and 21-line .docx built via MCP.
    for (label, orientation, direction) in [
        ("a4_land", "landscape", "horizontal"),
        ("a4_port", "portrait", "horizontal"),
        ("vert", "landscape", "vertical"),
    ] {
        for count in [20usize, 21usize] {
            let did = t.call("app_add_document", json!({ "kind": "docx" }))["document_id"].as_str().unwrap().to_string();
            t.call("docx_set_page_setup", json!({
                "document_id": did,
                "paper": "a4",
                "orientation": orientation,
                "text_direction": direction,
                "margins": { "top": margin_20mm_pt, "bottom": margin_20mm_pt, "left": margin_20mm_pt, "right": margin_20mm_pt },
                "grid": { "lines_per_page": 20 }
            }));
            t.call("docx_insert_text", json!({ "document_id": did, "at": { "paragraph": 0, "offset": 0 }, "text": "Line 01" }));
            for i in 2..=count {
                t.call("docx_insert_paragraph", json!({
                    "document_id": did,
                    "paragraph": i - 2,
                    "position": "after",
                    "text": format!("Line {i:02}")
                }));
            }
            let path = t.save(&did, &format!("t15_{label}_{count}.docx"));
            let id_re = t.open(&path);
            assert_eq!(t.call("docx_get_page_setup", json!({ "document_id": id_re }))["sections"][0]["grid"]["type"], "lines");
            t.call("app_close_document", json!({ "document_id": id_re }));
            t.call("app_close_document", json!({ "document_id": did }));
        }
    }
}

/// T16, T17, T18, T20: 0-slide .pptx open (empty <p:sldIdLst/> and omitted <p:sldIdLst>),
/// save without edit, add slide & edit & save, delete last slide rule, and corrupt file rejection.
#[test]
fn k0160_t16_t17_t18_t20_zero_slide_pptx() {
    let mut t = T::new("k0160_zero_slide_pptx");

    for (label, omit) in [("empty_lst", false), ("no_lst", true)] {
        let bytes = make_zero_slide_pptx(omit);
        // T16: ibis_formats::open succeeds with 0 slides, layouts, theme_colors, slide_size.
        let opened = ibis_formats::open(bytes.clone()).unwrap_or_else(|e| panic!("{label}: open failed: {e}"));
        assert!(opened.presentation.slides.is_empty(), "{label}: slides must be empty");
        assert!(!opened.presentation.layouts.is_empty(), "{label}: layouts must be loaded from sldMasterIdLst");
        assert!(!opened.presentation.theme_colors.is_empty(), "{label}: theme_colors must be loaded");
        assert!(opened.presentation.slide_size.width > 0 && opened.presentation.slide_size.height > 0);

        let path = t.dir.join(format!("zero_{label}.pptx"));
        std::fs::write(&path, &bytes).unwrap();

        // T17: MCP open -> list_slides=[], get_theme ok, get_slide(1) -> out_of_range.
        let id = t.open(&path);
        assert_eq!(t.call("pptx_list_slides", json!({ "document_id": id }))["slides"], json!([]));
        let theme = t.call("pptx_get_theme", json!({ "document_id": id }));
        assert!(theme["colors"].is_object());
        assert_eq!(t.err("pptx_get_slide", json!({ "document_id": id, "slide": 1 })), "out_of_range");

        // T18: save as-is (0 slides) and reopen -> still 0 slides.
        let saved0 = t.save(&id, &format!("zero_{label}_resaved.pptx"));
        let id_re0 = t.open(&saved0);
        assert_eq!(t.call("pptx_list_slides", json!({ "document_id": id_re0 }))["slides"], json!([]));
        t.call("app_close_document", json!({ "document_id": id_re0 }));

        // T17: add 1st slide -> set text -> save -> reopen -> verify slide & text preserved.
        t.call("pptx_add_slide", json!({ "document_id": id }));
        let list1 = t.call("pptx_list_slides", json!({ "document_id": id }));
        assert_eq!(list1["slides"].as_array().unwrap().len(), 1);
        let slide1 = t.call("pptx_get_slide", json!({ "document_id": id, "slide": 1 }));
        let shape_id = slide1["shapes"][0]["shape_id"].as_u64().unwrap();
        t.call("pptx_set_shape_text", json!({ "document_id": id, "slide": 1, "shape": shape_id, "text": format!("Hello {label}") }));
        // T18: deleting the last remaining slide is still rejected.
        assert_eq!(t.err("pptx_delete_slide", json!({ "document_id": id, "slide": 1 })), "unsupported_operation");

        let saved1 = t.save(&id, &format!("zero_{label}_added1.pptx"));
        let id_re1 = t.open(&saved1);
        let slide1_re = t.call("pptx_get_slide", json!({ "document_id": id_re1, "slide": 1 }));
        assert_eq!(slide1_re["shapes"][0]["text"], format!("Hello {label}"));
        t.call("app_close_document", json!({ "document_id": id_re1 }));
        t.call("app_close_document", json!({ "document_id": id }));
    }

    // T20: genuinely broken packages (corrupt ZIP or missing masters) are still rejected.
    let bad_pptx = t.dir.join("broken.pptx");
    std::fs::write(&bad_pptx, b"PK\x03\x04corrupt-zip-data").unwrap();
    assert!(ibis_formats::open(b"PK\x03\x04corrupt-zip-data".to_vec()).is_err());
    assert_eq!(t.err("app_open_document", json!({ "path": bad_pptx.to_string_lossy() })), "unsupported_format");
    let broken_no_master = {
        let mut pkg = Package::open(make_zero_slide_pptx(true)).unwrap();
        let pres = pkg.xml_mut("ppt/presentation.xml").unwrap();
        let root = pres.root_element().unwrap();
        if let Some(m) = pres.child(root, "sldMasterIdLst") {
            pres.detach(m);
        }
        pkg.save(Default::default()).unwrap()
    };
    assert!(ibis_formats::open(broken_no_master).is_err(), "0-slide pptx with no master must fail");
}

/// T23: End-to-end MCP workflow starting with NO pre-existing files (`app_add_document` for xlsx/docx/pptx).
#[test]
fn k0160_t23_end_to_end_from_blank_mcp_documents() {
    let mut t = T::new("k0160_t23_e2e");

    // 1. xlsx: blank -> data -> pie chart -> save.
    let xid = t.call("app_add_document", json!({ "kind": "xlsx" }))["document_id"].as_str().unwrap().to_string();
    let sheet = t.call("xlsx_list_sheets", json!({ "document_id": xid }))["sheets"][0]["name"].as_str().unwrap().to_string();
    t.call("xlsx_set_cells", json!({ "document_id": xid, "sheet": sheet, "range": "A1:B5", "values": [["Item", "Val"], ["A", 40], ["B", 30], ["C", 20], ["D", 10]] }));
    t.call("xlsx_insert_chart", json!({ "document_id": xid, "sheet": sheet, "kind": "pie", "data_range": "A1:B5", "title": "Sales" }));
    let xout = t.save(&xid, "e2e.xlsx");
    assert!(xout.exists());

    // 2. docx: blank -> 20 lines/page -> footer page number -> save.
    let did = t.call("app_add_document", json!({ "kind": "docx" }))["document_id"].as_str().unwrap().to_string();
    t.call("docx_set_page_setup", json!({ "document_id": did, "paper": "a4", "orientation": "landscape", "grid": { "lines_per_page": 20 } }));
    t.call("docx_set_footer", json!({ "document_id": did, "parts": [{ "text": "Page " }, { "field": "page" }, { "text": " / " }, { "field": "numpages" }], "alignment": "center" }));
    let dout = t.save(&did, "e2e.docx");
    assert!(dout.exists());

    // 3. pptx: blank -> add slide -> set notes (K0199) -> save.
    let pid = t.call("app_add_document", json!({ "kind": "pptx" }))["document_id"].as_str().unwrap().to_string();
    t.call("pptx_add_slide", json!({ "document_id": pid }));
    t.call("pptx_set_notes", json!({ "document_id": pid, "slide": 1, "text": "Speaker notes for slide 1" }));
    let pout = t.save(&pid, "e2e.pptx");
    let pid2 = t.open(&pout);
    assert_eq!(t.call("pptx_get_notes", json!({ "document_id": pid2, "slide": 1 }))["notes"], "Speaker notes for slide 1");
}
