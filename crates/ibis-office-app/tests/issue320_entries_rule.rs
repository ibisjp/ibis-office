// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #320 T24 (every entry takes an Access file): the places that choose a file for a SQL query are listed here and all of them know `.mdb` and `.accdb`: the three file choosers of the
//! sheet screen's SQL panel (new input, an input that is missing, an input added to a query) go through `all_extensions`, which has every `SqlInputKind`; the tools of the MCP (`xlsx_add_sql_query`
//! and `xlsx_refresh_sql_query`) check a path in one place, `existing_path`, whose list has both; the browser's drop of a file takes nothing but a CSV. Other screens (document, presentation) have
//! no SQL input.

use std::path::Path;

fn source(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

#[test]
fn every_entry_of_the_sql_query_takes_an_access_file() {
    let panel = source("ibis-office-xlsx/src/sql_query.rs");
    let choosers = panel.matches("prompt_for_paths(").count();
    assert_eq!(choosers, 3, "the file choosers of the SQL panel (a new one: update this rule and the design's table)");
    assert_eq!(panel.matches("filters: sql_data_filters()").count(), choosers, "each chooser uses sql_data_filters() covering every SQL input kind");
    assert!(panel.contains("PickerSubset::SqlDataSources"), "sql_data_filters must come from PickerSubset::SqlDataSources");
    let sql_exts = ibis_formats::document_types::subset_extensions(ibis_formats::document_types::PickerSubset::SqlDataSources);
    assert!(sql_exts.contains(&"mdb") && sql_exts.contains(&"accdb"), "PickerSubset::SqlDataSources must include Access extensions: {sql_exts:?}");
    // The browser takes a dropped CSV only.
    assert!(panel.contains("if kind != SqlInputKind::Csv {"), "the browser's drop");
    let tools = source("ibis-doc-service/src/tools_xlsx_sql.rs");
    assert_eq!(tools.matches("paths::resolve(").count(), 1, "one place checks a path for the MCP's SQL tools");
    let resolve = tools.split("paths::resolve(").nth(1).and_then(|s| s.split("true").next()).unwrap();
    assert!(resolve.contains("PickerSubset::SqlDataSources"), "paths::resolve must use PickerSubset::SqlDataSources: {resolve}");
    assert!(tools.matches("existing_path(").count() >= 3, "the add and the refresh both use it");
    let kinds = source("ibis-doc-model/src/query/sql_def.rs");
    assert!(kinds.contains("document_types::sql_source_extensions"), "sql_def.rs must resolve extensions from document_types");
    assert_eq!(ibis_doc_model::query::SqlInputKind::Access.extensions(), &["mdb", "accdb"]);
}
