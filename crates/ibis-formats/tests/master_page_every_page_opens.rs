// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! The master view's list has a picture of every page but the one shown: each page of a file is built as a file of its own (`master_page::build`) and opens as a slide.
use ibis_formats::master_page;

#[test]
fn every_master_page_of_the_plan_builds_a_file_that_opens() {
    if !fixtures_present() { return; }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test/editing/pptx-plan.pptx");
    let data = std::fs::read(&path).expect("the plan");
    let pages = master_page::pages(&data).expect("the pages");
    assert!(pages.len() > 2, "{} pages", pages.len());
    let mut failed = Vec::new();
    for page in &pages {
        let built = master_page::build(&data, &page.part).map_err(|e| format!("build: {e:?}")).and_then(|temp| ibis_formats::open(temp).map_err(|e| format!("open: {e:?}")));
        match built {
            Ok(opened) if !opened.presentation.slides.is_empty() => {}
            Ok(_) => failed.push(format!("{}: no slide", page.part)),
            Err(e) => failed.push(format!("{}: {e}", page.part)),
        }
    }
    assert!(failed.is_empty(), "{} of {} pages do not open: {}", failed.len(), pages.len(), failed.join("; "));
}

/// The company's own test files this file reads (`test/<folder>`): in a tree that has none of them the tests say so and end (`ibis_doc_model::test_fixture`, GitHub issue #348).
fn fixtures_present() -> bool {
    ["editing"].iter().all(|f| ibis_doc_model::test_fixture::folder(f).is_some())
}
