// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0172 §6 Condition 3 (rule test): all limited-grid clipping ("do not draw outside the grid")
//! goes through the single source of truth in `limited_grid.rs` (`grid_clip_bounds`, `band_spans`, `limit_px`).
use std::path::Path;

fn read_src(rel: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

#[test]
fn k0172_single_limited_grid_boundary_source_of_truth() {
    let limited = read_src("src/limited_grid.rs");
    assert_eq!(limited.matches("fn grid_clip_bounds(").count(), 1, "single grid_clip_bounds helper");
    assert_eq!(limited.matches("fn band_spans(").count(), 1, "single band_spans helper");
    assert_eq!(limited.matches("fn limit_px(").count(), 1, "single limit_px helper");

    let sheet_view = read_src("src/sheet_view.rs");
    assert!(
        sheet_view.contains("limited_grid::grid_clip_bounds("),
        "sheet_view.rs must clip grid/fills/borders/text via limited_grid::grid_clip_bounds"
    );
    assert!(
        !sheet_view.contains("size(px(lw + 1.0), px(lh + 1.0))"),
        "sheet_view.rs must not use ad-hoc +1.0 grid_box outside limited_grid::grid_clip_bounds"
    );

    let sheet_ui = read_src("src/sheet_ui.rs");
    assert!(
        sheet_ui.contains("limited_grid::band_spans("),
        "sheet_ui.rs render_sheet_headers must bound header bands via limited_grid::band_spans"
    );
    assert!(
        sheet_ui.contains("limited_grid::limit_px(sheet, scale, Some(self.grid_caps()))"),
        "sheet_ui.rs render_page_break_preview must bound overlay via limited_grid::limit_px"
    );

    let workspace_hooks = read_src("src/workspace_hooks.rs");
    assert!(
        workspace_hooks.contains("limited_grid::band_spans("),
        "workspace_hooks.rs render_frozen_panes must bound frozen divider lines via limited_grid::band_spans"
    );
}
