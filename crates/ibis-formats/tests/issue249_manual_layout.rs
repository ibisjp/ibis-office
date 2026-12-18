// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 unit & round-trip tests (`tasks/doc/test-design/issue-249-chart-outer-manual-layout.md`):
//! - T01 (U): `layoutTarget="inner"` + `xMode="edge"` / `yMode="edge"` parsing
//! - T03 (U): omitted `layoutTarget` defaults to `LayoutTarget::Outer` (ECMA-376 21.2.3.19)
//! - T09 (U): `wMode="edge"` / `hMode="edge"` parsing (and omitted mode defaults to `Factor`)
//! - T11/T12 (U): partial `c:manualLayout` (x/y only, w/h only)
//! - T13 (U): empty `<c:manualLayout/>`, empty `<c:layout/>`, absent `<c:layout>` -> `None`
//! - T23 (U): PPTX / XLSX / DOCX save & reopen preserves `c:manualLayout` children verbatim without adding omitted elements

use std::path::Path;
use std::sync::Arc;

use ibis_doc_model::{Block, FlowRunKind, LayoutMode, LayoutTarget, ManualPlotLayout, Presentation, ShapeKind};
use ibis_ooxml::zip::{Archive, EntryMeta, Writer};

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap()
}

/// Replace `<c:plotArea>`'s `<c:layout>` in a chart XML part inside an OOXML zip package.
fn patch_chart_layout(src_path: &Path, chart_part: &str, layout_xml: &str) -> Vec<u8> {
    let raw = std::fs::read(src_path).unwrap_or_else(|e| panic!("read {}: {e}", src_path.display()));
    let archive = Archive::new(Arc::from(raw)).expect("open zip");
    let mut writer = Writer::new();
    for entry in archive.entries() {
        let mut data = archive.read(entry).expect("read entry");
        if entry.name == chart_part {
            let xml = String::from_utf8(data).expect("utf8 chart xml");
            let patched = replace_plot_area_layout(&xml, layout_xml);
            data = patched.into_bytes();
        }
        writer.add(&entry.name, EntryMeta::default(), &data).expect("add zip entry");
    }
    writer.finish().expect("finish zip")
}

fn replace_plot_area_layout(xml: &str, layout_xml: &str) -> String {
    let start = xml.find("<c:plotArea>").expect("<c:plotArea> not found") + "<c:plotArea>".len();
    let rest = &xml[start..];
    let after_existing = if rest.starts_with("<c:layout/>") {
        start + "<c:layout/>".len()
    } else if rest.starts_with("<c:layout>") {
        let end = rest.find("</c:layout>").expect("</c:layout>") + "</c:layout>".len();
        start + end
    } else {
        start
    };
    format!("{}{}{}", &xml[..start], layout_xml, &xml[after_existing..])
}

fn first_chart(pres: &Presentation) -> &ibis_doc_model::Chart {
    for slide in &pres.slides {
        for shape in &slide.shapes {
            if let ShapeKind::Chart(c) = &shape.kind {
                return c;
            }
        }
    }
    if let Some(flow) = &pres.flow {
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    if let FlowRunKind::Shape(s) = &run.kind
                        && let ShapeKind::Chart(c) = &s.kind
                    {
                        return c;
                    }
                }
            }
        }
    }
    panic!("no chart found in presentation");
}

fn read_zip_xml(bytes: &[u8], part: &str) -> String {
    let archive = Archive::new(Arc::from(bytes.to_vec())).expect("open saved zip");
    let entry = archive.entries().iter().find(|e| e.name == part).expect("find saved chart part");
    String::from_utf8(archive.read(entry).expect("read saved chart part")).expect("utf8")
}

#[test]
fn t249_unit_t01_t03_t09_t11_t12_t13_parsing_all_three_formats() {
    let sources = [
        ("pptx", repo_root().join("test/editing/pptx-chart-inserted-by-powerpoint.pptx"), "ppt/charts/chart1.xml"),
        ("xlsx", repo_root().join("test/corpus-report/xlsx/x5f-default-row-height.xlsx"), "xl/charts/chart1.xml"),
        ("docx", repo_root().join("test/editing/docx-chart.docx"), "word/charts/chart1.xml"),
    ];

    for (tag, src, part) in sources {
        // T01: inner + edge x/y, omitted wMode/hMode (= Factor)
        let a01 = patch_chart_layout(
            &src,
            part,
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
        );
        let p = ibis_formats::open(a01).expect("open A01").presentation;
        assert_eq!(
            first_chart(&p).plot_area,
            Some(ManualPlotLayout {
                target: LayoutTarget::Inner,
                x_mode: LayoutMode::Edge,
                y_mode: LayoutMode::Edge,
                w_mode: LayoutMode::Factor,
                h_mode: LayoutMode::Factor,
                x: Some(25_000),
                y: Some(20_000),
                w: Some(50_000),
                h: Some(50_000),
            }),
            "{tag} A01"
        );

        // T03: omitted layoutTarget defaults to Outer
        let a03 = patch_chart_layout(
            &src,
            part,
            r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
        );
        let p = ibis_formats::open(a03).expect("open A03").presentation;
        assert_eq!(
            first_chart(&p).plot_area.expect("{tag} A03").target,
            LayoutTarget::Outer,
            "{tag} A03 omitted layoutTarget must default to Outer"
        );

        // T09: wMode=edge & hMode=edge
        let a08 = patch_chart_layout(
            &src,
            part,
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:wMode val="edge"/><c:hMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/><c:w val="0.8"/><c:h val="0.75"/></c:manualLayout></c:layout>"#,
        );
        let p = ibis_formats::open(a08).expect("open A08").presentation;
        let ml = first_chart(&p).plot_area.expect("A08 plot_area");
        assert_eq!(ml.w_mode, LayoutMode::Edge, "{tag} A08 wMode");
        assert_eq!(ml.h_mode, LayoutMode::Edge, "{tag} A08 hMode");
        assert_eq!(ml.w, Some(80_000), "{tag} A08 w");
        assert_eq!(ml.h, Some(75_000), "{tag} A08 h");

        // T11: x/y only
        let a09 = patch_chart_layout(
            &src,
            part,
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/></c:manualLayout></c:layout>"#,
        );
        let p = ibis_formats::open(a09).expect("open A09").presentation;
        let ml = first_chart(&p).plot_area.expect("A09 plot_area");
        assert_eq!((ml.x, ml.y, ml.w, ml.h), (Some(25_000), Some(20_000), None, None), "{tag} A09");

        // T12: w/h only (omitted xMode/yMode -> Factor)
        let a10 = patch_chart_layout(
            &src,
            part,
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
        );
        let p = ibis_formats::open(a10).expect("open A10").presentation;
        let ml = first_chart(&p).plot_area.expect("A10 plot_area");
        assert_eq!((ml.x, ml.y, ml.w, ml.h), (None, None, Some(50_000), Some(50_000)), "{tag} A10");
        assert_eq!((ml.x_mode, ml.y_mode), (LayoutMode::Factor, LayoutMode::Factor), "{tag} A10");

        // T13: empty manualLayout / empty layout / absent layout -> None (automatic)
        for (kind, xml) in [
            ("empty-manual", r#"<c:layout><c:manualLayout/></c:layout>"#),
            ("empty-layout", r#"<c:layout/>"#),
            ("no-layout", ""),
        ] {
            let bytes = patch_chart_layout(&src, part, xml);
            let p = ibis_formats::open(bytes).expect("open T13").presentation;
            assert_eq!(first_chart(&p).plot_area, None, "{tag} {kind} must parse as None (automatic)");
        }
    }
}

/// T23: Save and reopen on PPTX, XLSX, and DOCX for A02, A03, A06, A09 preserves `c:manualLayout`
/// children verbatim and does NOT insert omitted elements (e.g. does not add `layoutTarget="outer"` to A03).
#[test]
fn t249_manual_layout_round_trips() {
    let sources = [
        ("pptx", repo_root().join("test/editing/pptx-chart-inserted-by-powerpoint.pptx"), "ppt/charts/chart1.xml"),
        ("xlsx", repo_root().join("test/corpus-report/xlsx/x5f-default-row-height.xlsx"), "xl/charts/chart1.xml"),
        ("docx", repo_root().join("test/editing/docx-chart.docx"), "word/charts/chart1.xml"),
    ];
    let cases = [
        (
            "A02",
            r#"<c:layout><c:manualLayout><c:layoutTarget val="outer"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
            true,
        ),
        (
            "A03",
            r#"<c:layout><c:manualLayout><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
            false,
        ),
        (
            "A06",
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:x val="0.1"/><c:y val="0.05"/><c:w val="0.5"/><c:h val="0.5"/></c:manualLayout></c:layout>"#,
            true,
        ),
        (
            "A09",
            r#"<c:layout><c:manualLayout><c:layoutTarget val="inner"/><c:xMode val="edge"/><c:yMode val="edge"/><c:x val="0.25"/><c:y val="0.2"/></c:manualLayout></c:layout>"#,
            true,
        ),
    ];

    for (tag, src, part) in sources {
        for (case_name, layout_xml, had_target) in cases {
            let input = patch_chart_layout(&src, part, layout_xml);
            let opened = ibis_formats::open(input).unwrap_or_else(|e| panic!("open {tag} {case_name}: {e}"));
            let before_ml = first_chart(&opened.presentation).plot_area;
            let saved = opened
                .source
                .save(&opened.presentation, ibis_formats::SaveOptions::default())
                .unwrap_or_else(|e| panic!("save {tag} {case_name}: {e}"));

            let saved_xml = read_zip_xml(&saved, part);
            assert!(
                saved_xml.contains(layout_xml),
                "{tag} {case_name}: saved chart XML must keep c:manualLayout verbatim"
            );
            if !had_target {
                assert!(
                    !saved_xml.contains("layoutTarget"),
                    "{tag} {case_name}: save must NOT add omitted layoutTarget element"
                );
            }
            let reopened = ibis_formats::open(saved).expect("reopen saved");
            assert_eq!(
                first_chart(&reopened.presentation).plot_area,
                before_ml,
                "{tag} {case_name}: reopened plot_area must equal original"
            );
        }
    }
}
