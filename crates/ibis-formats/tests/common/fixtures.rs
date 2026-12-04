// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a test finds the company's own documents (GitHub issue #348): the public repository has `test/benchmark` and `test/fixtures` only, so a clone that runs `cargo test` has no
//! `test/corpus-report/` and the like. A test that needs such a folder asks for it here: when it is not there (or has no file), the test says so, with the folder and why, and ends without
//! checking anything (libtest counts it as passed: the `skipped:` line, with how many have been skipped so far in the run, is what tells it from a test that checked). A folder that is there is
//! always read, and a file that is missing from it, or damaged, fails the test as ever.
use std::path::PathBuf;

/// `test/<relative>/` of the repository when it holds at least one file, else `None` after saying that the test is skipped.
pub fn folder(relative: &str) -> Option<PathBuf> {
    ibis_doc_model::test_fixture::folder(relative)
}
