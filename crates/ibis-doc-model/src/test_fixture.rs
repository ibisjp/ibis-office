// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! Where a test finds the company's own documents (GitHub issue #348): the public repository has `test/benchmark` and `test/fixtures` only, so a clone that runs `cargo test` has no
//! `test/editing/` and the like. A test that needs such a file asks for it here: when it is not there, the test says so (the `skipped:` line, with how many have been skipped so far in the run)
//! and ends without checking anything (libtest counts it as passed; the scenario runner counts it as skipped). A file that is there is always read, and one that is damaged fails the test as ever.
//! `IBIS_REQUIRE_FIXTURES=1` (the full run in the tree that has the files) turns every skip into a failure.
//! For the tests of every crate (the path is `<repository>/test/<relative>`, found from this crate's own folder).
//! The app projects of iOS, Android and macOS (`apps/`: Xcode, Gradle, Objective-C, Java, the Quick Look extensions) are not published either
//! (2026-12-22, the user: they stay private; `scripts/copyToGitHub.sh` copies `crates` but not `apps`). A test that reads a file of `apps/`
//! asks for it with the `app_*` functions: in a tree without `apps/` the test is skipped the same way; in a tree with `apps/` a missing file
//! fails as ever (a file that moved is not hidden by a skip). Other crates' tests that cannot depend on this crate take this file by `#[path]`.
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static SKIPPED: AtomicUsize = AtomicUsize::new(0);

/// What the scenario runner finds as the payload of a scenario that needed a file this tree does not have (`require`) or a typeface this PC does not have (`skip_for_typeface`), saying what it
/// needed: the scenario is skipped, not failed.
#[derive(Debug)]
pub struct Skipped(pub String);

fn root() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test")
}

fn say(relative: &str) {
    say_missing(&format!("test/{relative}"), "the public repository has test/benchmark and test/fixtures only");
}

/// Says that the test is skipped for want of `what` (a path from the repository's top) and `why` it is not in this tree.
fn say_missing(what: &str, why: &str) {
    // In the tree that has the company's own files (the morning's full run sets `IBIS_REQUIRE_FIXTURES=1`) a test that finds one missing fails: a skip there would go unseen among the passed.
    if std::env::var_os("IBIS_REQUIRE_FIXTURES").is_some_and(|v| v != "0" && !v.is_empty()) {
        panic!("{what} is not in this tree, and IBIS_REQUIRE_FIXTURES is set: a test is not skipped here");
    }
    let so_far = SKIPPED.fetch_add(1, Ordering::SeqCst) + 1;
    let test = std::thread::current().name().unwrap_or("a test").to_string();
    eprintln!("skipped: {test} needs {what}, which is not in this tree ({why}) [skipped so far in this run: {so_far}]");
}

/// The repository's top (this crate's folder is `<top>/crates/<crate>`).
fn top() -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

const NO_APPS: &str = "the public repository leaves out the app projects, apps/";

/// Whether this tree has the app projects (`apps/`). Without them, says that the test is skipped (for a test that checks `apps/` in only a
/// part of it: the rest is still checked).
pub fn apps_present(what: &str) -> bool {
    if top().join("apps").is_dir() {
        return true;
    }
    say_missing(what, NO_APPS);
    false
}

/// `<top>/<relative>` for a file of the app projects (`relative` starts with `apps/`), or `None` after saying that the test is skipped when
/// this tree has no `apps/`. With `apps/` here the path is given even when the file is missing, so that reading it fails.
pub fn app_path(relative: &str) -> Option<PathBuf> {
    assert!(relative.starts_with("apps/"), "{relative}: a path of the app projects starts with apps/");
    apps_present(relative).then(|| top().join(relative))
}

/// The text of `<top>/<relative>` (a file of `apps/`), or `None` after saying that the test is skipped.
pub fn app_text(relative: &str) -> Option<String> {
    app_path(relative).map(|p| std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

/// The bytes of `<top>/<relative>` (a file of `apps/`), or `None` after saying that the test is skipped.
pub fn app_bytes(relative: &str) -> Option<Vec<u8>> {
    app_path(relative).map(|p| std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

/// For a test that cannot return early (a scenario deep in its steps): the text of `<top>/<relative>` (a file of `apps/`), or the scenario
/// ends here as skipped.
pub fn require_app_text(relative: &str) -> String {
    match app_text(relative) {
        Some(t) => t,
        None => std::panic::resume_unwind(Box::new(Skipped(format!("{relative}, which is not in this tree")))),
    }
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
        None => std::panic::resume_unwind(Box::new(Skipped(format!("test/{relative}, which is not in this tree")))),
    }
}

/// The scenario ends here as skipped, for want of the typeface `name` on this PC (a Mac has no Calibri of its own). `IBIS_REQUIRE_FIXTURES` is about files, not this.
pub fn skip_for_typeface(name: &str) -> ! {
    std::panic::resume_unwind(Box::new(Skipped(format!("the typeface {name}, which ibisOffice does not have on this PC"))))
}
