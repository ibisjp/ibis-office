// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #249 T26 architectural rule test:
//! There is ONE place that parses `c:plotArea/c:layout/c:manualLayout` (`crates/ibis-formats/src/chart.rs::manual_plot_layout`)
//! and ONE place that resolves `inner`/`outer` and `edge`/`factor` modes into the plot box
//! (`crates/ibis-office-render/src/chart_view.rs::resolve_plot_area`), shared across DOCX, XLSX, PPTX, ODP,
//! all chart types, screen rendering, and PDF export.

use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap().to_path_buf()
}

fn walk_rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(name, "target" | "tests" | "examples" | "benches") {
                continue;
            }
            walk_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

#[test]
fn t249_one_place_resolves_the_plot_box() {
    let root = repo_root();
    let crates_dir = root.join("crates");
    let mut rs_files = Vec::new();
    walk_rs_files(&crates_dir, &mut rs_files);

    // 1. Only `crates/ibis-formats/src/chart.rs` reads `layoutTarget` from DrawingML XML.
    let mut layout_target_readers = Vec::new();
    // 2. Only `crates/ibis-office-render/src/chart_view.rs` reads `LayoutTarget` / `LayoutMode` to resolve the plot box.
    let mut layout_resolvers = Vec::new();
    // 3. Only `crates/ibis-office-render/src/chart_view.rs` defines `fn resolve_plot_area` and reads `chart.plot_area` for layout.
    let mut plot_area_readers = Vec::new();

    for file in &rs_files {
        let rel = file.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        if rel.contains("/tests/") || rel.ends_with("_tests.rs") {
            continue;
        }
        let src = std::fs::read_to_string(file).unwrap();
        // Strip unit-test tail (`#[cfg(test)] mod tests`) when scanning production code.
        let prod = src.split("#[cfg(test)]").next().unwrap_or(&src);

        if prod.contains("\"layoutTarget\"") {
            layout_target_readers.push(rel.clone());
        }
        if prod.contains("LayoutTarget::Outer") || prod.contains("LayoutMode::Edge") {
            layout_resolvers.push(rel.clone());
        }
        if prod.contains(".plot_area") {
            plot_area_readers.push(rel.clone());
        }
    }

    assert_eq!(
        layout_target_readers,
        vec!["crates/ibis-formats/src/chart.rs"],
        "T26: only crates/ibis-formats/src/chart.rs may parse XML layoutTarget"
    );

    // `chart.rs` constructs `LayoutTarget`/`LayoutMode`; `chart_view.rs` resolves them.
    let mut expected_resolvers = vec![
        "crates/ibis-formats/src/chart.rs".to_string(),
        "crates/ibis-office-render/src/chart_view.rs".to_string(),
    ];
    layout_resolvers.sort();
    expected_resolvers.sort();
    assert_eq!(
        layout_resolvers, expected_resolvers,
        "T26: only chart.rs (parser) and chart_view.rs (single resolver) may branch on LayoutTarget/LayoutMode"
    );

    assert_eq!(
        plot_area_readers,
        vec!["crates/ibis-office-render/src/chart_view.rs"],
        "T26: only chart_view.rs may read chart.plot_area for layout (shared by DOCX, XLSX, PPTX, ODP, screen, and PDF)"
    );

    let chart_view = std::fs::read_to_string(root.join("crates/ibis-office-render/src/chart_view.rs")).unwrap();
    assert!(
        chart_view.contains("pub(crate) fn resolve_plot_area("),
        "T26: single resolver `resolve_plot_area` must exist in chart_view.rs"
    );
    assert!(
        chart_view.contains("resolve_plot_area(chart, w, h, px_per_point, res)"),
        "T26: chart_element must delegate plot box calculation to resolve_plot_area"
    );
    // Verify `chart_element` does not bypass `resolve_plot_area` with a separate `chart.plot_area.map` call.
    assert!(
        !chart_view.contains("chart.plot_area.map("),
        "T26: no duplicate chart.plot_area.map(...) calculation outside resolve_plot_area"
    );
    // Verify `chart_layout_snapshot` and rendering share single helpers for pie circle, radar web, and legend area.
    for helper in ["fn pie_outer_circle(", "fn radar_web_circle(", "fn legend_area("] {
        assert!(
            chart_view.contains(helper),
            "T26: shared layout helper `{helper}` must exist in chart_view.rs"
        );
    }
    assert!(
        chart_view.matches("pie_outer_circle(").count() >= 3,
        "T26: pie_outer_circle must be called by both drawing and chart_layout_snapshot"
    );
    assert!(
        chart_view.matches("radar_web_circle(").count() >= 3,
        "T26: radar_web_circle must be called by both drawing and chart_layout_snapshot"
    );
    assert!(
        chart_view.matches("legend_area(").count() >= 4,
        "T26: legend_area must be called by legend_element, available_plot_frame, and chart_layout_snapshot"
    );
}
