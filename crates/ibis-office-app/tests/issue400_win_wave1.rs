// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Windows and common Wave 1: W1-A (the top of the body under headers of odd, even and first pages), W1-B (an empty paragraph
//! with indents beside a floating table in compatibility mode 14 and below) and W1-C (half-width spaces compressed with characterSpacingControl in
//! compatibility mode 14 and below). Design: `tasks/doc/test-design/issue-400-win-wave1.md`; the documents are written by
//! `scripts/gen-issue400-win-wave1-fixtures.py` under `test/fixtures/issue400-win-wave1/`.
//!
//! Each document is exported to PDF by ibisOffice and its lines are read: a label ("C0nnPp", "CnnnW1") is found on its page and its baseline
//! (and for W1-C the places of its letters) measured. Today's values are in `golden.<os>.tsv` of each part; to write them from today's build:
//! `IBIS_400_WRITE_GOLDEN=1 cargo test --release -p ibis-office-app --test issue400_win_wave1 -- --ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn part_dir(part: &str) -> PathBuf {
    root().join("test/fixtures/issue400-win-wave1").join(part)
}

fn table(part: &str, name: &str) -> Vec<BTreeMap<String, String>> {
    let tsv = std::fs::read_to_string(part_dir(part).join(name)).unwrap_or_else(|_| panic!("{part}/{name}"));
    let mut lines = tsv.lines();
    let header: Vec<String> = lines.next().expect("a header").trim_start_matches("# ").split('\t').map(String::from).collect();
    lines.filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| header.iter().cloned().zip(l.split('\t').map(String::from)).collect()).collect()
}

/// A line of a page: its baseline (from the top of the page) and its characters from left to right.
struct Line {
    y: f32,
    chars: Vec<CharBox>,
}

impl Line {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

/// The lines of every page of a PDF (characters put in lines by their baseline, the bottom of their cells).
fn pages(pdf: Vec<u8>) -> Vec<Vec<Line>> {
    let mut container = PdfContainer::from_bytes(pdf).expect("the PDF opens");
    let count = ibis_pdf::scene::collect_pages(&mut container).expect("its pages").len();
    (0..count)
        .map(|page| {
            let chars: Vec<CharBox> = interpret::interpret_page_scene(&mut container, page).expect("the page").text_index.chars;
            let mut lines: Vec<Line> = Vec::new();
            for c in chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
                match lines.iter_mut().find(|l| (l.y - c.rect_pt.y1).abs() < 0.5) {
                    Some(l) => l.chars.push(c),
                    None => lines.push(Line { y: c.rect_pt.y1, chars: vec![c] }),
                }
            }
            for l in &mut lines {
                l.chars.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
            }
            lines.sort_by(|a, b| a.y.total_cmp(&b.y));
            lines
        })
        .collect()
}

/// ibisOffice's PDFs of every document of a part, by the document's name; exported once a run.
fn exported(part: &'static str) -> &'static BTreeMap<String, Vec<Vec<Line>>> {
    static PARTS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<&'static str, &'static BTreeMap<String, Vec<Vec<Line>>>>>> = std::sync::OnceLock::new();
    let mut parts = PARTS.get_or_init(Default::default).lock().unwrap();
    if let Some(done) = parts.get(part) {
        return done;
    }
    let dir = root().join("target/issue400-win-wave1").join(part);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut docs: Vec<PathBuf> = std::fs::read_dir(part_dir(part)).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "docx")).collect();
    docs.sort();
    let mut out = BTreeMap::new();
    for doc in docs {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(&doc)
            .output()
            .expect("the app runs");
        assert!(done.status.success(), "{}: {}", doc.display(), String::from_utf8_lossy(&done.stderr));
        let stem = doc.file_stem().unwrap().to_string_lossy().to_string();
        out.insert(stem.clone(), pages(std::fs::read(dir.join(format!("{stem}.pdf"))).expect("a PDF was written")));
    }
    let leaked: &'static BTreeMap<String, Vec<Vec<Line>>> = Box::leak(Box::new(out));
    parts.insert(part, leaked);
    leaked
}

/// The first line of the document holding `label`, with the number of its page.
fn find<'a>(doc: &'a [Vec<Line>], label: &str) -> Option<(usize, &'a Line)> {
    doc.iter().enumerate().find_map(|(p, lines)| lines.iter().find(|l| l.text().contains(label)).map(|l| (p, l)))
}

// --- Today's values ---

/// Today's values of a part: one row a key, its numbers.
fn golden(part: &str) -> BTreeMap<String, Vec<f32>> {
    let name = format!("golden.{}.tsv", std::env::consts::OS);
    let tsv = std::fs::read_to_string(part_dir(part).join(&name)).unwrap_or_else(|_| panic!("{part}/{name}: write it with write_this_os_golden"));
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (k, v) = l.split_once('\t').expect("a key and numbers");
            (k.to_string(), v.split(',').map(|x| x.parse().expect("a number")).collect())
        })
        .collect()
}

fn write_golden(part: &str, values: &BTreeMap<String, Vec<f32>>) {
    let mut out = String::from("# key\tvalues (pt)\n");
    for (k, v) in values {
        out += &format!("{k}\t{}\n", v.iter().map(|x| format!("{x:.3}")).collect::<Vec<_>>().join(","));
    }
    std::fs::write(part_dir(part).join(format!("golden.{}.tsv", std::env::consts::OS)), out).unwrap();
}

/// Compares the values of `keys` with today's (to 0.01 pt).
fn same_as_today(part: &str, now: &BTreeMap<String, Vec<f32>>, keys: impl Iterator<Item = String>) {
    let today = golden(part);
    let mut wrong = Vec::new();
    let mut n = 0;
    for k in keys {
        n += 1;
        let same = matches!((now.get(&k), today.get(&k)), (Some(a), Some(b)) if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.01));
        if !same {
            wrong.push(format!("{k}: now {:?}, today {:?}", now.get(&k), today.get(&k)));
        }
    }
    assert!(n > 0, "no key picked");
    assert!(wrong.is_empty(), "{} of {n} unlike today:\n{}", wrong.len(), wrong.join("\n"));
}

// --- W1-A: the top of the body under headers by the kind of page ---

/// The baseline of the body's first line on each page: "a01/2" → [y].
fn a_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("a");
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        let id = if name.starts_with("ref") { "00".to_string() } else { name[1..].to_string() };
        for p in 1..=3 {
            if let Some((page, line)) = find(doc, &format!("C0{id}P{p}")) {
                out.insert(format!("{name}/{p}"), vec![line.y, page as f32 + 1.0]);
            }
        }
    }
    out
}

/// A page's body top against its reference: the same header (and footer) as the only header of a document, first page.
fn a_compare(pick: impl Fn(&BTreeMap<String, String>) -> bool) {
    let values = a_values();
    let mut wrong = Vec::new();
    let mut n = 0;
    for row in table("a", "pages.tsv").iter().filter(|r| pick(r)) {
        n += 1;
        let got = values.get(&format!("{}/{}", row["doc"], row["page"]));
        let want = values.get(&format!("{}/1", row["ref"]));
        let same = matches!((got, want), (Some(g), Some(w)) if (g[0] - w[0]).abs() <= 0.01 && g[1] == row["page"].parse::<f32>().unwrap());
        if !same {
            wrong.push(format!("{} page {} ({} header): body at {:?}, under that header alone {:?}", row["doc"], row["page"], row["kind"], got, want));
        }
    }
    assert!(n > 0);
    assert!(wrong.is_empty(), "{} of {n} pages:\n{}", wrong.len(), wrong.join("\n"));
}

fn even_odd(doc: &str) -> bool {
    !matches!(doc, "a05")
}

/// TA1: with evenAndOddHeaders, the body of an even page starts under that page's (even) header, as it would under that header alone.
#[test]
fn ta1_an_even_page_starts_under_its_own_header() {
    a_compare(|r| even_odd(&r["doc"]) && r["kind"] == "even");
}

/// TA2: odd pages and first pages (titlePg) likewise start under their own header.
#[test]
fn ta2_odd_and_first_pages_start_under_their_own_header() {
    a_compare(|r| even_odd(&r["doc"]) && r["kind"] != "even");
}

/// TA3: without evenAndOddHeaders every page starts under the one header (a guard).
#[test]
fn ta3_without_even_and_odd_headers_every_page_has_the_one_header() {
    a_compare(|r| r["doc"] == "a05");
}

/// TA4: what the requirement does not touch keeps today's places: the documents without evenAndOddHeaders, with headers that push nothing (a07),
/// and the references.
#[test]
fn ta4_untouched_documents_keep_todays_body_tops() {
    let values = a_values();
    same_as_today("a", &values, values.keys().filter(|k| k.starts_with("a05/") || k.starts_with("a07/") || k.starts_with("ref")).cloned().collect::<Vec<_>>().into_iter());
}

// --- W1-B: an empty paragraph with indents beside a floating table ---

/// For each case: [the baseline of its label, the baseline of the table's last row, the label's page].
fn b_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("b");
    let mut out = BTreeMap::new();
    for row in table("b", "cases.tsv") {
        let doc = &docs[&format!("b-compat{}", row["compat"])];
        let Some((page, label)) = find(doc, &format!("{}W1", row["id"])) else { continue };
        let Some(last) = doc[page].iter().find(|l| l.text().contains("Table3")) else { continue };
        out.insert(row["id"].clone(), vec![label.y, last.y, page as f32]);
    }
    out
}

/// The cases where the label is beside the table (its baseline not under the table's last row) or under it.
fn b_check(pick: impl Fn(&BTreeMap<String, String>) -> bool, beside: bool) {
    let values = b_values();
    let mut wrong = Vec::new();
    let mut n = 0;
    for row in table("b", "cases.tsv").iter().filter(|r| pick(r)) {
        n += 1;
        let ok = values.get(&row["id"]).is_some_and(|v| if beside { v[0] <= v[1] + 0.5 } else { v[0] > v[1] + 0.5 });
        if !ok {
            wrong.push(format!("{} compat {} table {} indent {}: label and the table's last row {:?}", row["id"], row["compat"], row["table"], row["indent"], values.get(&row["id"])));
        }
    }
    assert!(n > 0);
    assert!(wrong.is_empty(), "{} of {n} cases not {}:\n{}", wrong.len(), if beside { "beside the table" } else { "under the table" }, wrong.join("\n"));
}

/// TB1: compatibility mode 14 and below: an empty paragraph whose indents leave no room is still put beside a table that leaves room in the
/// paragraph's unindented width, and the next paragraph comes beside the table too.
#[test]
fn tb1_below_mode_15_an_empty_paragraph_stays_beside_a_table_with_room() {
    b_check(|r| r["compat"] != "15" && r["table"] != "full", true);
}

/// TB2: a table as wide as the text leaves no room: the paragraph goes under it in every mode (a guard).
#[test]
fn tb2_a_full_width_table_puts_the_paragraph_under_it() {
    b_check(|r| r["table"] == "full", false);
}

/// TB3: compatibility mode 15 keeps today's places.
#[test]
fn tb3_mode_15_keeps_todays_places() {
    let values = b_values();
    let ids: Vec<String> = table("b", "cases.tsv").into_iter().filter(|r| r["compat"] == "15").map(|r| r["id"].clone()).collect();
    same_as_today("b", &values, ids.into_iter());
}

// --- W1-C: half-width spaces with compressed punctuation ---
//
// Word compresses the half-width spaces of a line (down to min_sp at most) only to pull the next word onto it: a short line that fits keeps its
// spaces. The long paragraphs ("fit") have a line width between their natural width and their width with every space at min_sp (cases.tsv).

/// The values of each case in each document: "<document>/<id>" → [the number of lines of the paragraph, then the gaps between the groups of letters
/// of its first line after the label].
fn c_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("c");
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        for row in table("c", "cases.tsv") {
            let Some((page, line)) = find(doc, &format!("{}W1", row["id"])) else { continue };
            // The lines of the paragraph: its first and the lines under it up to the next label.
            let at = doc[page].iter().position(|l| std::ptr::eq(l, line)).unwrap();
            let more = doc[page][at + 1..].iter().take_while(|l| !(l.text().starts_with('C') && l.text().contains("W1"))).count();
            let mut v = vec![1.0 + more as f32];
            // Groups of characters: a new group where a gap is wider than 0.5 pt (the letters of a group touch).
            for w in line.chars.windows(2) {
                let gap = w[1].rect_pt.x0 - w[0].rect_pt.x1;
                if gap > 0.5 {
                    v.push(gap);
                }
            }
            // The first gap is the one after the label.
            if v.len() > 1 {
                v.remove(1);
            }
            out.insert(format!("{name}/{}", row["id"]), v);
        }
    }
    out
}

fn c_docs() -> Vec<BTreeMap<String, String>> {
    table("c", "documents.tsv")
}

/// The tolerance of a width is 0.06 pt: Word lays out in twips (0.05 pt), so a width is off by up to one twip.
const WIDTH_TOLERANCE: f32 = 0.06;

/// Checks the long paragraphs of the compressing documents in mode 14 against the rule, for the cases `pick` takes: where every space at min_sp is
/// more than 1 pt narrower than the natural line, the paragraph is one line and its spaces are between min_sp and their width in the same
/// doNotCompress document; else it wraps as in that document.
fn c_check_fit(pick: impl Fn(&BTreeMap<String, String>, bool) -> bool) {
    let values = c_values();
    let mut wrong = Vec::new();
    let mut n = 0;
    for d in c_docs().iter().filter(|d| d["compat"] == "14" && d["characterSpacingControl"] != "doNotCompress") {
        let balance = d["balanceSingleByteDoubleByteWidth"] == "1";
        let mode = if balance { "balance" } else { "plain" };
        let natural_doc = format!("c-compat14-doNotCompress-{mode}");
        for row in table("c", "cases.tsv").iter().filter(|r| r["text"] == "fit" && r["mode"] == mode && pick(r, balance)) {
            n += 1;
            let got = values.get(&format!("{}/{}", d["document"], row["id"]));
            let natural = values.get(&format!("{natural_doc}/{}", row["id"]));
            let num = |k: &str| row[k].parse::<f32>().unwrap();
            let compressible = num("natural") - num("tight") > 1.0;
            let ok = match (got, natural) {
                (Some(g), Some(nat)) if compressible => {
                    let space = nat.get(1).copied().unwrap_or(f32::MAX);
                    g[0] == 1.0 && g.len() > 1 && g[1..].iter().all(|x| *x >= num("min_sp") - WIDTH_TOLERANCE && *x < space)
                }
                (Some(g), Some(nat)) => g[0] == nat[0],
                _ => false,
            };
            if !ok {
                wrong.push(format!(
                    "{} {} {} {} {} {mode}: lines and spaces {got:?}, doNotCompress {natural:?}, min_sp {}, compressible {compressible}",
                    d["document"], row["id"], row["typeface"], row["align"], row["lang"], row["min_sp"]
                ));
            }
        }
    }
    assert!(n > 0);
    assert!(wrong.is_empty(), "{} of {n}:\n{}", wrong.len(), wrong.join("\n"));
}

/// TC1: in mode 14 with compressPunctuation or compressPunctuationAndJapaneseKana, a line that would wrap pulls its last word in by compressing its
/// spaces down to min_sp at most (balanceSingleByteDoubleByteWidth: em/4; else xAvgCharWidth/2), whatever the alignment and the language; where
/// min_sp does not make it fit (Calibri, Cambria, Times New Roman with balance) it wraps as with doNotCompress. All 7 typefaces: Windows only, where
/// the typefaces are the files the line widths were set from.
#[cfg(windows)]
#[test]
fn tc1_a_line_pulls_its_last_word_in_by_compressing_spaces() {
    c_check_fit(|_, _| true);
}

/// TC2: the same on any OS for the typefaces whose widths are the same everywhere (Courier New, and with balance Arial and Times New Roman: their
/// stand-ins on Linux have the same widths, and min_sp is em/4).
#[test]
fn tc2_the_rule_holds_on_any_os_for_typefaces_of_the_same_widths() {
    c_check_fit(|r, balance| r["typeface"] == "Courier New" || (balance && matches!(r["typeface"].as_str(), "Arial" | "Times New Roman")));
}

/// TC3: a short line that fits keeps its spaces in every document: as wide as with doNotCompress (the same compat and balance), every typeface,
/// alignment and language.
#[test]
fn tc3_a_short_line_keeps_its_spaces() {
    let values = c_values();
    let mut wrong = Vec::new();
    let mut n = 0;
    for d in c_docs().iter().filter(|d| d["characterSpacingControl"] != "doNotCompress") {
        let mode = if d["balanceSingleByteDoubleByteWidth"] == "1" { "balance" } else { "plain" };
        let natural_doc = format!("c-compat{}-doNotCompress-{mode}", d["compat"]);
        for row in table("c", "cases.tsv").iter().filter(|r| r["text"] == "short") {
            n += 1;
            let got = values.get(&format!("{}/{}", d["document"], row["id"]));
            let want = values.get(&format!("{natural_doc}/{}", row["id"]));
            let same = matches!((got, want), (Some(g), Some(w)) if g.len() == w.len() && g.iter().zip(w).all(|(a, b)| (a - b).abs() <= 0.01));
            if !same {
                wrong.push(format!("{} {} {}: {got:?}, doNotCompress {want:?}", d["document"], row["id"], row["typeface"]));
            }
        }
    }
    assert!(n > 0);
    assert!(wrong.is_empty(), "{} of {n}:\n{}", wrong.len(), wrong.join("\n"));
}

/// TC4: what the requirement does not touch keeps today's lines and widths: doNotCompress, mode 15, and spaces beside Japanese (#164).
#[test]
#[cfg_attr(not(windows), ignore = "W1-C c/ fixtures regenerated on Windows (2026-12-21); refresh c/golden.{macos,linux}.tsv via IBIS_400_WRITE_GOLDEN=1")]
fn tc4_untouched_spaces_keep_todays_widths() {
    let values = c_values();
    let cjk: Vec<String> = table("c", "cases.tsv").into_iter().filter(|r| r["text"] == "cjk").map(|r| r["id"].clone()).collect();
    let keys: Vec<String> = values
        .keys()
        .filter(|k| {
            let (doc, id) = k.split_once('/').unwrap();
            doc.contains("doNotCompress") || doc.starts_with("c-compat15") || cjk.iter().any(|c| c == id)
        })
        .cloned()
        .collect();
    same_as_today("c", &values, keys.into_iter());
}

/// The fixtures hold what the design lists (a guard on the fixtures, not on ibisOffice).
#[test]
fn the_fixtures_cover_the_design() {
    let pages = table("a", "pages.tsv");
    assert_eq!(pages.len(), 30);
    for kind in ["default", "even", "first"] {
        assert!(pages.iter().any(|r| r["kind"] == kind), "{kind}");
    }
    let b = table("b", "cases.tsv");
    assert_eq!(b.len(), 72);
    for compat in ["11", "12", "14", "15"] {
        for t in ["left", "right", "full"] {
            assert_eq!(b.iter().filter(|r| r["compat"] == compat && r["table"] == t).count(), 6, "{compat} {t}");
        }
    }
    let c = table("c", "cases.tsv");
    assert_eq!(c.len(), 175);
    for mode in ["plain", "balance"] {
        assert_eq!(c.iter().filter(|r| r["text"] == "fit" && r["mode"] == mode).count(), 56, "{mode}");
    }
    assert_eq!(c.iter().filter(|r| r["text"] == "short").count(), 56);
    assert_eq!(c_docs().len(), 12);
}

/// Writes this OS's goldens of the three parts from today's build: not a test of ibisOffice.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_golden("a", &a_values());
    write_golden("b", &b_values());
    write_golden("c", &c_values());
}
