// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0236 T14 (`tasks/doc/test-design/K0236.md`):
//! Occupancy ("is a cell empty?") must have a single shared definition (`is_cell_occupied` / `range_has_occupied`)
//! across `goto_special::current_region`, `filter::current_region`, `chart_source_range`, and `chart_preview_range`,
//! and `chart_insert.rs` must not fall back to scanning the sheet's used range when the selection is empty.

use std::path::Path;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates")
        .parent()
        .expect("repo root")
        .to_path_buf()
}

fn prod_source(src: &str) -> &str {
    src.split("#[cfg(test)]").next().unwrap_or(src)
}

fn fn_body<'a>(src: &'a str, sig: &str) -> &'a str {
    let start = src.find(sig).unwrap_or_else(|| panic!("missing `{sig}`"));
    let rest = &src[start..];
    let brace = rest.find('{').expect("function opening brace");
    let mut depth = 0usize;
    for (idx, ch) in rest[brace..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &rest[..brace + idx + 1];
                }
            }
            _ => {}
        }
    }
    panic!("unclosed brace for `{sig}`");
}

#[test]
fn k0236_single_occupancy_definition_across_chart_and_region() {
    let root = repo_root();

    let goto_src = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/src/goto_special.rs")).unwrap();
    let goto_prod = prod_source(&goto_src);
    assert!(goto_prod.contains("pub(crate) fn is_cell_occupied("), "goto_special.rs must define shared is_cell_occupied");
    assert!(goto_prod.contains("pub(crate) fn range_has_occupied("), "goto_special.rs must define shared range_has_occupied");
    let goto_cr = fn_body(goto_prod, "pub(crate) fn current_region(");
    assert!(goto_cr.contains("is_cell_occupied"), "goto_special::current_region must use is_cell_occupied");
    assert!(!goto_cr.contains("value.is_empty()"), "goto_special::current_region must not duplicate occupancy check");

    let filter_src = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/src/filter.rs")).unwrap();
    let filter_prod = prod_source(&filter_src);
    let filter_cr = fn_body(filter_prod, "pub(crate) fn current_region(&self)");
    assert!(filter_cr.contains("goto_special::current_region"), "filter::current_region must delegate to goto_special::current_region");
    assert!(!filter_cr.contains("value.is_empty()"), "filter::current_region must not duplicate occupancy check");

    let chart_src = std::fs::read_to_string(root.join("crates/ibis-office-xlsx/src/chart_insert.rs")).unwrap();
    let chart_prod = prod_source(&chart_src);
    let source_fn = fn_body(chart_prod, "pub(crate) fn chart_source_range(&self)");
    let preview_fn = fn_body(chart_prod, "pub(crate) fn chart_preview_range(&self)");

    for (name, body) in [("chart_source_range", source_fn), ("chart_preview_range", preview_fn)] {
        assert!(body.contains("range_has_occupied"), "{name} must use shared goto_special::range_has_occupied");
        assert!(!body.contains("value.is_empty()"), "{name} must not define its own occupancy check");
        assert!(!body.contains("found_num"), "{name} must not fall back to the sheet's used numeric range (#137 removed)");
        assert!(!body.contains("&sheet.cells"), "{name} must not scan the whole sheet");
    }
    assert!(preview_fn.contains("goto_special::current_region"), "chart_preview_range must share goto_special::current_region");

    let shapes_src = std::fs::read_to_string(root.join("crates/ibis-formats/src/save/xlsx_shapes.rs")).unwrap();
    let shapes_prod = prod_source(&shapes_src);
    let ex_cells_fn = fn_body(shapes_prod, "fn ex_cells(");
    assert!(
        !ex_cells_fn.contains("Sheet1!$B$2:$B$5"),
        "ex_cells must not invent hardcoded Sheet1!$B$2:$B$5 sample references for empty refs"
    );
}
