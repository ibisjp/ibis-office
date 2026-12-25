// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.

//! GitHub issue #252: every operation a macro can record (`HostMutation`, crates/ibis-vba-runtime/src/protocol.rs) is one the editor puts in the book
//! (`apply_mutations_atomic`, crates/ibis-office-xlsx/src/vba_bridge.rs), or one of `REFUSED`, which the macro is told of (1004: the scenario
//! `shell::issue252_ranges_h1_what_the_book_cannot_take_is_refused`). One that is in neither would say it was done and change nothing.

use std::collections::BTreeSet;
use std::path::Path;

/// Refused in the editor. Take the operation out of here when the editor applies it.
const REFUSED: [&str; 7] = ["AddChart", "AddListObject", "AddShape", "DeleteShape", "RefreshPivot", "SetAutoFilter", "SetPageSetup"];

fn source(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).unwrap_or_else(|e| panic!("{path}: {e}")).replace("\r\n", "\n")
}

/// From the line that starts with `head` to the first `}` at the start of a line.
fn item<'a>(text: &'a str, head: &str) -> &'a str {
    let start = text.find(head).unwrap_or_else(|| panic!("no `{head}`"));
    let end = text[start..].find("\n}").unwrap_or_else(|| panic!("no end of `{head}`"));
    &text[start..start + end]
}

fn recorded() -> BTreeSet<String> {
    let text = source("ibis-vba-runtime/src/protocol.rs");
    // The variants are four spaces in; their fields are deeper.
    item(&text, "pub enum HostMutation {")
        .lines()
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|l| l.chars().take_while(char::is_ascii_alphanumeric).collect())
        .collect()
}

fn applied() -> BTreeSet<String> {
    let text = source("ibis-office-xlsx/src/vba_bridge.rs");
    let mut names = BTreeSet::new();
    for line in item(&text, "pub fn apply_mutations_atomic(").lines() {
        let line = line.trim();
        // An arm: `"InsertRows" | "DeleteRows" => {`.
        let Some((pattern, _)) = line.split_once("=>").filter(|(p, _)| p.starts_with('"')) else { continue };
        names.extend(pattern.split('|').map(|n| n.trim().trim_matches('"').to_owned()));
    }
    names
}

#[test]
fn every_recorded_operation_is_applied_or_refused() {
    let (recorded, applied) = (recorded(), applied());
    assert!(recorded.len() >= 24, "the operations are read from the enum: {recorded:?}");
    assert!(applied.len() >= 15, "the arms are read from the function: {applied:?}");
    let refused: BTreeSet<String> = REFUSED.iter().map(|s| s.to_string()).collect();
    let lost: Vec<_> = recorded.iter().filter(|n| !applied.contains(*n) && !refused.contains(*n)).collect();
    assert!(lost.is_empty(), "a macro records these and nothing puts them in the book: {lost:?}");
    let unknown: Vec<_> = applied.iter().chain(&refused).filter(|n| !recorded.contains(*n)).collect();
    assert!(unknown.is_empty(), "no macro records these (a name changed?): {unknown:?}");
    let both: Vec<_> = applied.intersection(&refused).collect();
    assert!(both.is_empty(), "applied and refused: take them out of REFUSED: {both:?}");
}

/// An operation the function does not know is not passed over.
#[test]
fn an_unknown_operation_is_not_ignored() {
    let text = source("ibis-office-xlsx/src/vba_bridge.rs");
    let ignored = item(&text, "pub fn apply_mutations_atomic(").lines().any(|l| matches!(l.trim(), "_ => {}" | "_ => (),"));
    assert!(!ignored, "`_ => {{}}` in apply_mutations_atomic drops an operation without a word");
}
