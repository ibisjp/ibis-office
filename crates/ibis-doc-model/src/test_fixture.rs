// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a test finds the company's own documents (GitHub issue #348): the public repository has `test/benchmark` and `test/fixtures` only, so a clone that runs `cargo test` has no
//! `test/editing/` and the like. A test that needs such a file asks for it here: when it is not there, the test says so (the `skipped:` line, with how many have been skipped so far in the run)
//! and ends without checking anything (libtest counts it as passed; the scenario runner counts it as skipped). A file that is there is always read, and one that is damaged fails the test as ever.
//! `IBIS_REQUIRE_FIXTURES=1` (the full run in the tree that has the files) turns every skip into a failure.
//! For the tests of every crate (the path is `<repository>/test/<relative>`, found from this crate's own folder).
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static SKIPPED: AtomicUsize = AtomicUsize::new(0);

/// What the scenario runner finds as the payload of a scenario that needed a file this tree does not have (`require`): the scenario is skipped, not failed.
#[derive(Debug)]
pub struct Skipped(pub String);

fn root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test")
}

fn say(relative: &str) {
    // In the tree that has the company's own files (the morning's full run sets `IBIS_REQUIRE_FIXTURES=1`) a test that finds one missing fails: a skip there would go unseen among the passed.
    if std::env::var_os("IBIS_REQUIRE_FIXTURES").is_some_and(|v| v != "0" && !v.is_empty()) {
        panic!("test/{relative} is not in this tree, and IBIS_REQUIRE_FIXTURES is set: a test is not skipped here");
    }
    let so_far = SKIPPED.fetch_add(1, Ordering::SeqCst) + 1;
    let test = std::thread::current().name().unwrap_or("a test").to_string();
    eprintln!("skipped: {test} needs test/{relative}, which is not in this tree (the public repository has test/benchmark and test/fixtures only) [skipped so far in this run: {so_far}]");
}

/// `test/<relative>` (a file or a folder) when it is there, else `None` after saying that the test is skipped.
pub fn path(relative: &str) -> Option<PathBuf> {
    let path = root().join(relative);
    if path.exists() {
        return Some(path);
    }
    say(relative);
    None
}

/// `test/<relative>/` when it holds at least one file, else `None` after saying that the test is skipped.
pub fn folder(relative: &str) -> Option<PathBuf> {
    let path = root().join(relative);
    if std::fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some()) {
        return Some(path);
    }
    say(relative);
    None
}

/// The bytes of `test/<relative>`, or `None` after saying that the test is skipped.
pub fn bytes(relative: &str) -> Option<Vec<u8>> {
    path(relative).map(|p| std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

/// The text of `test/<relative>`, or `None` after saying that the test is skipped.
pub fn text(relative: &str) -> Option<String> {
    path(relative).map(|p| std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

/// For a test that cannot return early (a scenario deep in its steps): `test/<relative>`, or the scenario ends here as skipped (the runner takes the `Skipped` payload for a skip, not a failure).
pub fn require(relative: &str) -> PathBuf {
    match path(relative) {
        Some(p) => p,
        None => std::panic::resume_unwind(Box::new(Skipped(relative.to_string()))),
    }
}
