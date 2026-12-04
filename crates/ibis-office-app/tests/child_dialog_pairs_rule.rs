// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0134 (docs/rule/uiDesignRule.md 3, tasks/doc/test-design/K0134-ui-rows.md appendix B): every pair of a dialog and the dialog it opens (P-01...) is in `child_dialog_pairs.tsv`,
//! and a pair that is marked `child` goes through the shared mechanism (`open_child_dialog` / `close_child_dialog`, or `Format::extra_dialogs` drawn over the parent) and has its
//! scenario in `src/tests/shell/k0134_child_dialogs.rs` (the child opens, the parent stays behind, Escape closes the child only, the parent is back). The number of pairs that are not
//! on the mechanism yet (`PENDING`) only goes down: lower it with each pair that is moved. A pair marked `layer` is a confirmation box (a layer above the dialog; the calls are in
//! `ask_call_sites.tsv`), one marked `outside` has a reason (it is not a dialog opened from a dialog).
use std::path::Path;

/// Pairs of appendix B that are not on the shared mechanism yet. Lower it when a pair is moved (the test fails if the count is above or below it).
const PENDING: usize = 0;

struct Pair {
    id: String,
    status: String,
    source: String,
    scenario: String,
    note: String,
}

fn pairs() -> Vec<Pair> {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/child_dialog_pairs.tsv")).unwrap();
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            Pair { id: c[0].into(), status: c[1].into(), source: c.get(2).copied().unwrap_or("").into(), scenario: c.get(3).copied().unwrap_or("").into(), note: c.get(4).copied().unwrap_or("").into() }
        })
        .collect()
}

#[test]
fn every_pair_of_appendix_b_is_in_the_table() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().parent().unwrap();
    let design = std::fs::read_to_string(root.join("tasks/doc/test-design/K0134-ui-rows.md")).unwrap();
    let mut in_design: Vec<String> = design
        .lines()
        .filter_map(|l| l.strip_prefix("| P-").and_then(|r| r.split(' ').next()).map(|n| format!("P-{n}")))
        .collect();
    in_design.sort();
    in_design.dedup();
    let mut in_table: Vec<String> = pairs().into_iter().map(|p| p.id).collect();
    in_table.sort();
    assert_eq!(in_design, in_table, "appendix B of the design and child_dialog_pairs.tsv list the same pairs");
}

#[test]
fn a_pair_marked_child_goes_through_the_shared_mechanism_and_has_its_scenario() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scenarios = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tests/shell/k0134_child_dialogs.rs")).unwrap();
    let mut bad = Vec::new();
    let mut pending = 0;
    for p in pairs() {
        match p.status.as_str() {
            "child" => {
                let (file, marker) = p.source.split_once('|').unwrap_or((&p.source, ""));
                let path = crates.join(format!("ibis-office-{}", file));
                let source = std::fs::read_to_string(&path).unwrap_or_default();
                if marker.is_empty() || !source.contains(marker) {
                    bad.push(format!("{}: {file} does not contain `{marker}`", p.id));
                }
                if p.scenario.is_empty() || !scenarios.contains(&format!("\"{}\"", p.scenario)) {
                    bad.push(format!("{}: no scenario `{}` in k0134_child_dialogs.rs", p.id, p.scenario));
                }
            }
            "mode" => {
                if p.scenario.is_empty() || !scenarios.contains(&format!("\"{}\"", p.scenario)) {
                    bad.push(format!("{}: no scenario `{}` in k0134_child_dialogs.rs", p.id, p.scenario));
                }
            }
            "layer" => {
                if p.scenario.is_empty() || !scenarios.contains(&format!("\"{}\"", p.scenario)) {
                    bad.push(format!("{}: no scenario `{}` in k0134_child_dialogs.rs", p.id, p.scenario));
                }
            }
            "outside" => {
                if !p.note.starts_with("outside: ") {
                    bad.push(format!("{}: an `outside` pair needs its reason (`outside: ...`)", p.id));
                }
            }
            "pending" => pending += 1,
            other => bad.push(format!("{}: unknown status `{other}`", p.id)),
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(pending, PENDING, "the pairs not yet on the shared mechanism: lower PENDING in this test with each pair moved (and never raise it)");
}

/// P-22: the confirmation boxes asked in the source are the ones in `ask_call_sites.tsv` (a box added or removed changes the table and so is looked at: it is a layer above the dialog,
/// and the scenario of P-22 shows that the dialog stays open under it).
#[test]
fn the_confirmation_boxes_asked_in_the_source_are_in_the_table() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let patterns = [".ask(", ".ask_yes_no(", ".ask_with_buttons(", ".ask_number(", "show_alert(", "show_panel_message("];
    fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "target" || n == "tests") {
                    continue;
                }
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") && path.file_name().is_some_and(|n| n != "tests.rs" && n != "scenarios.rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(crates, &mut files);
    let mut found: Vec<(String, usize)> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let n: usize = text.lines().map(|l| { let code = l.split("//").next().unwrap_or(""); patterns.iter().map(|p| code.matches(p).count()).sum::<usize>() }).sum();
        if n > 0 {
            found.push((file.strip_prefix(crates).unwrap().to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"), n));
        }
    }
    found.sort();
    let table = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ask_call_sites.tsv")).unwrap();
    let mut listed: Vec<(String, usize)> = table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (f, n) = l.split_once('\t').unwrap();
            (f.to_string(), n.trim().parse().unwrap())
        })
        .collect();
    listed.sort();
    assert_eq!(found, listed, "the calls of confirmation boxes in the source and tests/ask_call_sites.tsv are the same");
}
