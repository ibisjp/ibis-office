// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! #80 E / A07: the public Ichitaro documents (`ICHITARO_CORPUS_DIR`, the folder with `sources.tsv`; they are not in the repository, and nothing of their content
//! is written to a test, a table or a log: only counts and hashes). Without the folder the tests return at once.
//!
//! - `corpus_table` reads every file and, when `ICHITARO_TABLE_OUT` names a file, writes the table of what was read (A07's values: take them before a change
//!   of the reader). When `ICHITARO_TABLE_IN` names a table, the new values are compared with it: the files named in `ICHITARO_TABLE_CHANGES` (a comma list
//!   of file names, the ones a change is meant to alter) may differ, any other difference fails.
//! - Every file is read on a thread of its own; a panic or more than 10 seconds is a failure (E02).
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

fn root() -> Option<PathBuf> {
    std::env::var_os("ICHITARO_CORPUS_DIR").map(PathBuf::from)
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The values of one file: `ok` or the error message, the units, records and diagnostics of the decoded body, hashes of the units and of the HTML of the document
/// that was read (its text, runs and tables), and what was left out.
fn row(data: &[u8]) -> Vec<String> {
    let mut row = Vec::new();
    // The text that shows (what is between the tags of the HTML, without white space) and its hash: trailing empty paragraphs and the like are not in it.
    let mut visible_columns = vec!["-".to_string(), "-".to_string()];
    match ibis_jtd::read(data) {
        Ok(presentation) => {
            row.push("ok".to_string());
            let html = ibis_jtd::export_html(&presentation).unwrap_or_default();
            match ibis_jtd::inspect(data) {
                Ok(decoded) => {
                    let units: Vec<u8> = decoded.units.iter().flat_map(|u| u.to_le_bytes()).collect();
                    row.extend([decoded.units.len().to_string(), decoded.records.len().to_string(), decoded.diagnostics.len().to_string(), hex(&units)]);
                }
                Err(_) => row.extend(["-".into(), "-".into(), "-".into(), "-".into()]),
            }
            row.extend([html.len().to_string(), hex(&html)]);
            let mut visible = String::new();
            let mut in_tag = false;
            for c in String::from_utf8_lossy(&html).chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    c if !in_tag && !c.is_whitespace() && c != char::from_u32(0x3000).unwrap() => visible.push(c),
                    _ => {}
                }
            }
            visible_columns = vec![visible.chars().count().to_string(), hex(visible.as_bytes())];
        }
        Err(error) => {
            row.push(format!("err: {error}"));
            row.extend(std::iter::repeat_n("-".to_string(), 6));
        }
    }
    match ibis_jtd::omitted_content(data) {
        Ok(omitted) => row.extend([omitted.additional_sheets.to_string(), omitted.embedded_objects.to_string()]),
        Err(_) => row.extend(["-".into(), "-".into()]),
    }
    row.extend(visible_columns);
    row
}

fn files(root: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| {
            let n = n.to_ascii_lowercase();
            [".jtd", ".jtt", ".jtdc", ".jttc"].iter().any(|x| n.ends_with(x))
        })
        .collect();
    names.sort();
    names
}

fn table(root: &std::path::Path) -> BTreeMap<String, (Vec<String>, Duration)> {
    let mut out = BTreeMap::new();
    for name in files(root) {
        let data = std::fs::read(root.join(&name)).unwrap();
        let start = Instant::now();
        // A thread each: a panic is a result, not the end of the run.
        let handle = std::thread::Builder::new().stack_size(64 << 20).spawn(move || row(&data)).unwrap();
        let values = match handle.join() {
            Ok(values) => values,
            Err(_) => vec!["PANIC".to_string()],
        };
        out.insert(name, (values, start.elapsed()));
    }
    out
}

#[test]
fn corpus_table() {
    let Some(root) = root() else { return };
    let table = table(&root);
    assert!(!table.is_empty(), "no Ichitaro files in {}", root.display());
    let mut panics = Vec::new();
    let mut slow = Vec::new();
    let mut failed = Vec::new();
    for (name, (values, time)) in &table {
        if values[0] == "PANIC" {
            panics.push(name.clone());
        }
        if *time > Duration::from_secs(10) {
            slow.push(name.clone());
        }
        if values[0].starts_with("err") {
            failed.push(format!("{name}: {}", values[0]));
        }
    }
    let total: Duration = table.values().map(|(_, t)| *t).sum();
    let longest = table.iter().max_by_key(|(_, (_, t))| *t).map(|(n, (_, t))| format!("{n} {t:?}")).unwrap_or_default();
    eprintln!("corpus: {} files, {} could not be read, total {total:?}, longest {longest}", table.len(), failed.len());
    for line in &failed {
        eprintln!("corpus failed: {line}");
    }
    if let Some(out) = std::env::var_os("ICHITARO_TABLE_OUT") {
        let text: String = table.iter().map(|(n, (v, _))| format!("{n}\t{}\n", v.join("\t"))).collect();
        std::fs::write(out, text).unwrap();
    }
    // E01: every public document is read (it was 242 of 244 before #80: the body in a sheet, a variant of a record).
    assert!(failed.is_empty(), "files that could not be read: {failed:?}");
    assert!(panics.is_empty(), "panics: {panics:?}");
    assert!(slow.is_empty(), "over 10 seconds: {slow:?}");
    if let Some(previous) = std::env::var_os("ICHITARO_TABLE_IN") {
        let before = std::fs::read_to_string(previous).unwrap();
        let allowed: Vec<String> = std::env::var("ICHITARO_TABLE_CHANGES").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(String::from).collect();
        let mut seen = std::collections::BTreeSet::new();
        let mut differences = Vec::new();
        let mut changed = Vec::new();
        for line in before.lines() {
            let (name, rest) = line.split_once('\t').unwrap();
            seen.insert(name.to_string());
            let now = table.get(name).map(|(v, _)| v.join("\t"));
            // The columns a newer table has beyond the old one are not compared.
            let now = now.map(|n| n.split(char::from(9u8)).take(rest.split(char::from(9u8)).count()).collect::<Vec<_>>().join("	"));
            if now.as_deref() != Some(rest) {
                if allowed.iter().any(|a| a == name) {
                    changed.push(name.to_string());
                } else {
                    differences.push(name.to_string());
                }
            }
        }
        eprintln!("corpus: changed as allowed: {changed:?}");
        assert!(differences.is_empty(), "files whose values changed and were not named: {differences:?}");
        let _ = seen;
    }
}

/// #80 L03 / L04 / L05 (waiting): which page a frame is on. The right pages (`frame-pages.tsv` in the corpus folder: file name, frame number, page; no text) are not known until the
/// publisher's PDF or a real Ichitaro gives them (O3 / O4), so nothing is decided from guesses: this test is ignored and counted in the report (L07). When the table is filled the
/// ignore is taken off and the candidates for the clue (the unread fields of a record, `PageMark`, the y of a frame against the page's height) are compared with it, a clue that is
/// right in every row being the only one taken.
#[test]
#[ignore = "枠の頁: 正解待ち（O3/O4）"]
fn frame_pages_wait_for_the_right_answers() {
    let Some(root) = root() else { return };
    let table = std::fs::read_to_string(root.join("frame-pages.tsv")).unwrap_or_default();
    assert!(table.lines().any(|l| !l.trim().is_empty()), "frame-pages.tsv is empty: the right pages are not known yet (O3/O4)");
}

/// #80: a frame anchored to the paper is a box at the place the paper says, in the paragraph of its anchor, so on that paragraph's page. The tables of the two public forms
/// noin1 and noin2 of Akita city (the documents `noin1-2.jtd` and `noin2-2.jtd`; the publisher's PDFs `noin1-1.pdf` and `noin2-1.pdf` of the same forms, rendered at 254 dpi,
/// have the outer border of the table of page 1 at x 15.1 mm and y 20.8 mm and that of page 2 at x 16.9 mm and y 24.0 mm: the frames 0 and 5 of the document, at
/// (15.00, 20.77) and (16.84, 23.95) mm).
#[test]
fn paper_frames_are_on_the_page_of_their_anchor_at_the_place_of_the_publishers_pdf() {
    use ibis_doc_model::{Block, FlowRunKind};
    let Some(root) = root() else { return };
    for name in ["city_akita_lg_jp_noin1-2.jtd", "city_akita_lg_jp_noin2-2.jtd"] {
        let Ok(data) = std::fs::read(root.join(name)) else { continue };
        let presentation = ibis_jtd::read(&data).unwrap();
        let flow = presentation.flow.as_ref().unwrap();
        // (page of the paragraph by the page breaks before it, x and y in mm)
        let mut found = Vec::new();
        let mut page = 1;
        for block in &flow.body {
            if let Block::Paragraph(p) = block {
                for run in &p.runs {
                    match &run.kind {
                        FlowRunKind::PageBreak => page += 1,
                        FlowRunKind::Shape(shape) => {
                            if let Some(f) = &shape.floating {
                                found.push((page, f.offset_x as f64 / 36_000.0, f.offset_y as f64 / 36_000.0, shape.frame.width as f64 / 36_000.0));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        eprintln!("{name}: {found:?}");
        let near = |a: f64, b: f64| (a - b).abs() <= 0.2;
        assert_eq!(found.len(), 2, "{name}: {found:?}");
        assert!(found[0].0 == 1 && near(found[0].1, 15.1) && near(found[0].2, 20.8), "{name}: {found:?}");
        assert!(found[1].0 == 2 && near(found[1].1, 16.9) && near(found[1].2, 24.0), "{name}: {found:?}");
    }
}
