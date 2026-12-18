// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0160 structural rules (tasks/doc/test-design/K0160-youtube-mcp-6items.md):
//! - T04 (R4): default chart series colouring is centralised in `Chart::apply_default_series_colors`,
//!   with no duplicated accent colour loop in `tools_xlsx_chart.rs` or `chart_insert.rs`.
//! - T14 (R12): lines-per-page -> `linePitch` (floor in twips) is centralised in `PageSetup`
//!   and shared by both the docx page-setup dialog and MCP `docx_set_page_setup`.

use std::path::Path;

fn repo_file(rel: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("read {rel}: {e}"))
}

#[test]
fn k0160_t04_chart_default_series_colors_are_centralized() {
    let model = repo_file("crates/ibis-doc-model/src/chart.rs");
    assert!(model.contains("pub fn apply_default_series_colors("), "Chart::apply_default_series_colors must exist in ibis-doc-model");
    assert!(model.contains("pub fn varies_by_point("), "ChartGroup::varies_by_point must exist in ibis-doc-model");

    for path in [
        "crates/ibis-doc-service/src/tools_xlsx_chart.rs",
        "crates/ibis-office-xlsx/src/chart_insert.rs",
    ] {
        let src = repo_file(path);
        assert!(src.contains("apply_default_series_colors("), "{path} must call Chart::apply_default_series_colors");
        assert!(!src.contains("series.fill = ibis_doc_model::Fill::Solid") && !src.contains("series.fill=ibis_doc_model::Fill::Solid"), "{path} must not duplicate the series colour loop");
    }
}

#[test]
fn k0160_t14_lines_per_page_pitch_calculation_is_centralized() {
    let model = repo_file("crates/ibis-doc-model/src/flow.rs");
    assert!(model.contains("pub fn line_pitch_for_area("), "PageSetup::line_pitch_for_area must exist in ibis-doc-model");
    assert!(model.contains("pub fn line_pitch_for_lines("), "PageSetup::line_pitch_for_lines must exist in ibis-doc-model");

    let ui = repo_file("crates/ibis-office-docx/src/page_setup.rs");
    assert!(ui.contains("PageSetup::line_pitch_for_area("), "page_setup.rs must delegate to PageSetup::line_pitch_for_area");
    assert!(!ui.contains("twip_round(across_area /"), "page_setup.rs must not round line_pitch upward");

    let mcp = repo_file("crates/ibis-doc-service/src/tools_docx_set.rs");
    assert!(mcp.contains("line_pitch_for_lines("), "tools_docx_set.rs must call PageSetup::line_pitch_for_lines");
    assert!(mcp.contains("char_space_for_chars("), "tools_docx_set.rs must call PageSetup::char_space_for_chars");
}
