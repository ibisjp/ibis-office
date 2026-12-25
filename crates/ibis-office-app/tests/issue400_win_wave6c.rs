// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Windows and common Wave 6c:
//! - W6C-1 (`a/` — 14 docs): Page/margin-anchored floating tables
//!   (`<w:tblpPr w:vertAnchor="page"|"margin">`):
//!   - W6C-1a (`wa01`–`wa06`): `compat >= 15` 2-pass forward paragraph wrap (full-width and
//!     partial-width left/right/center, top-of-page and mid-page) [pre-fix FAIL, `#[ignore]`].
//!   - W6C-1b (`wa07`–`wa08`): `compat <= 14` (`12`/`14`) places the floating table directly
//!     below preceding paragraphs on page 1 instead of wrapping ahead or kicking to page 2
//!     [pre-fix FAIL, `#[ignore]`].
//!   - W6C-1c (`wa09`–`wa11`): multi-page spanning floating table page-1 `page_floats` /
//!     continuation stacking & repeated header row [pre-fix FAIL, `#[ignore]`].
//!   - Guards (`wa12`–`wa14`): `vertAnchor="text"`, non-overlapping `tblpY`, multi-page partial
//!     wrap [active PASS].
//! - W6C-2 (`b/` — 10 docs): `w:docGrid` + `<w:spacing w:line="0" w:lineRule="atLeast"/>`
//!   Windows Word 365 parity guards [active PASS].
//! - W6C-3 (`c/` — 10 docs): Header inline/anchored shapes & tables body-start `y` expansion
//!   Windows Word 365 parity guards [active PASS].
//! - W6C-4 (`d/` — 14 docs):
//!   - W6C-4a (`wd01`–`wd05`): `w:hint="eastAsia"` Cyrillic/Greek/Latin-Ext font slot Windows
//!     Word 365 parity guards [active PASS].
//!   - W6C-4b (`wd06`–`wd10`): Auto-layout tables where a `gridSpan` cell's `tcW` is smaller
//!     than the sum of its spanned `gridCol` widths (tracked changes, clean, `tblW=auto`,
//!     `compat=12`, alternating row spans) [pre-fix FAIL, `#[ignore]`].
//!   - Guards (`wd11`–`wd14`): `tblLayout="fixed"`, matching `tblGrid`, non-`gridSpan` oversized
//!     `tblGrid`, tracked `<w:trPr><w:del/>` rows [active PASS].
//!
//! Design: `tasks/doc/test-design/issue-400-win-wave6c.md`.
//! Fixtures: `test/fixtures/issue400-win-wave6c/{a,b,c,d}/` (`scripts/gen-issue400-win-wave6c-fixtures.py`).
//! Truth values: `word.tsv` measured with real Windows Word 365 COM.
//! Baseline goldens: `golden.<os>.tsv`, written via:
//! `IBIS_400_WRITE_GOLDEN=1 python scripts/cargo-shim/cargo test -j 2 --release -p ibis-office-app --test issue400_win_wave6c -- --ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn part_dir(part: &str) -> PathBuf {
    root().join("test/fixtures/issue400-win-wave6c").join(part)
}

fn table(part: &str, name: &str) -> Vec<BTreeMap<String, String>> {
    let tsv = std::fs::read_to_string(part_dir(part).join(name)).unwrap_or_else(|_| panic!("{part}/{name}"));
    let mut lines = tsv.lines();
    let header: Vec<String> = lines
        .next()
        .expect("a header")
        .trim_start_matches("# ")
        .split('\t')
        .map(String::from)
        .collect();
    lines
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| header.iter().cloned().zip(l.split('\t').map(String::from)).collect())
        .collect()
}

fn by_doc(rows: Vec<BTreeMap<String, String>>) -> BTreeMap<String, BTreeMap<String, String>> {
    rows.into_iter().map(|r| (r["doc"].clone(), r)).collect()
}

fn f32_col(row: &BTreeMap<String, String>, col: &str) -> f32 {
    row[col].parse::<f32>().unwrap_or_else(|_| panic!("bad float {col}={}", row[col]))
}

fn usize_col(row: &BTreeMap<String, String>, col: &str) -> usize {
    row[col].parse::<usize>().unwrap_or_else(|_| panic!("bad usize {col}={}", row[col]))
}

struct Line {
    y0: f32,
    y1: f32,
    chars: Vec<CharBox>,
}

impl Line {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

struct PdfPage {
    lines: Vec<Line>,
}

struct PdfDoc {
    pages: Vec<PdfPage>,
}

impl PdfDoc {
    fn page_count(&self) -> usize {
        self.pages.len()
    }

    /// Locate the first occurrence of `token` (non-whitespace) across all pages,
    /// returning `(page_1based, x0, y0)` from the starting glyph's `rect_pt`.
    fn find_token(&self, token: &str) -> Option<(usize, f32, f32)> {
        for (pi, page) in self.pages.iter().enumerate() {
            for line in &page.lines {
                let text = line.text();
                if let Some(byte_idx) = text.find(token) {
                    let char_idx = text[..byte_idx].chars().count();
                    let ch = &line.chars[char_idx];
                    return Some((pi + 1, ch.rect_pt.x0, ch.rect_pt.y0));
                }
            }
        }
        None
    }

    /// Locate the first line on `page_1based` whose text contains `needle`,
    /// returning its starting glyph's `y0`.
    fn find_y_on_page(&self, page_1based: usize, needle: &str) -> Option<f32> {
        let page = self.pages.get(page_1based.checked_sub(1)?)?;
        for line in &page.lines {
            let text = line.text();
            if let Some(byte_idx) = text.find(needle) {
                let char_idx = text[..byte_idx].chars().count();
                return Some(line.chars[char_idx].rect_pt.y0);
            }
        }
        None
    }
}

fn read_pdf_doc(pdf: Vec<u8>) -> PdfDoc {
    let mut container = PdfContainer::from_bytes(pdf).expect("PDF opens");
    let page_infos = ibis_pdf::scene::collect_pages(&mut container).expect("PDF pages");
    let mut pages = Vec::with_capacity(page_infos.len());
    for pi in 0..page_infos.len() {
        let scene = interpret::interpret_page_scene(&mut container, pi)
            .unwrap_or_else(|e| panic!("interpret page {pi}: {e:?}"));
        let mut lines: Vec<Line> = Vec::new();
        for c in scene.text_index.chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
            match lines.iter_mut().find(|l| (l.y1 - c.rect_pt.y1).abs() < 2.0) {
                Some(l) => {
                    l.y0 = l.y0.min(c.rect_pt.y0);
                    l.chars.push(c);
                }
                None => lines.push(Line {
                    y0: c.rect_pt.y0,
                    y1: c.rect_pt.y1,
                    chars: vec![c],
                }),
            }
        }
        for l in &mut lines {
            l.chars.sort_by(|a, b| a.rect_pt.x0.total_cmp(&b.rect_pt.x0));
        }
        lines.sort_by(|a, b| a.y0.total_cmp(&b.y0));
        pages.push(PdfPage { lines });
    }
    PdfDoc { pages }
}

fn exported_with(part: &'static str, print_markup: bool) -> &'static BTreeMap<String, PdfDoc> {
    static PARTS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<(&'static str, bool), &'static BTreeMap<String, PdfDoc>>>> =
        std::sync::OnceLock::new();
    let mut parts = PARTS.get_or_init(Default::default).lock().unwrap();
    if let Some(done) = parts.get(&(part, print_markup)) {
        return done;
    }
    let tag = if print_markup { format!("{part}-markup") } else { part.to_string() };
    let dir = root().join("target/issue400-win-wave6c").join(&tag);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let mut docs: Vec<PathBuf> = std::fs::read_dir(part_dir(part))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "docx"))
        .collect();
    docs.sort();
    let mut out = BTreeMap::new();
    for doc in docs {
        let stem = doc.file_stem().unwrap().to_string_lossy().to_string();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
        cmd.env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir);
        if print_markup {
            cmd.arg("--print-markup");
        }
        let done = cmd.arg(&doc).output().expect("ibisOffice runs");
        assert!(done.status.success(), "{}: {}", doc.display(), String::from_utf8_lossy(&done.stderr));
        let pdf_bytes = std::fs::read(dir.join(format!("{stem}.pdf"))).expect("PDF written");
        out.insert(stem, read_pdf_doc(pdf_bytes));
    }
    let leaked: &'static BTreeMap<String, PdfDoc> = Box::leak(Box::new(out));
    parts.insert((part, print_markup), leaked);
    leaked
}

// --- Golden helpers ---

fn golden(part: &str) -> BTreeMap<String, Vec<f32>> {
    let name = format!("golden.{}.tsv", std::env::consts::OS);
    let tsv = std::fs::read_to_string(part_dir(part).join(&name))
        .unwrap_or_else(|_| panic!("{part}/{name}: write it with write_this_os_golden"));
    tsv.lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let (k, v) = l.split_once('\t').expect("key and numbers");
            (k.to_string(), v.split(',').map(|x| x.parse().expect("number")).collect())
        })
        .collect()
}

fn write_golden(part: &str, values: &BTreeMap<String, Vec<f32>>) {
    let mut out = String::from("# key\tvalues (pt or counts)\n");
    for (k, v) in values {
        out += &format!(
            "{k}\t{}\n",
            v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(",")
        );
    }
    std::fs::write(part_dir(part).join(format!("golden.{}.tsv", std::env::consts::OS)), out).unwrap();
}

fn same_as_today(part: &str, now: &BTreeMap<String, Vec<f32>>, keys: &[&str]) {
    let today = golden(part);
    let mut wrong = Vec::new();
    for &k in keys {
        let same = matches!(
            (now.get(k), today.get(k)),
            (Some(a), Some(b)) if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.15)
        );
        if !same {
            wrong.push(format!("{k}: now {:?}, today {:?}", now.get(k), today.get(k)));
        }
    }
    assert!(!keys.is_empty());
    assert!(wrong.is_empty(), "{} of {} unlike baseline golden:\n{}", wrong.len(), keys.len(), wrong.join("\n"));
}

// --- Part value extractors ---

/// `[pages, pre1_pg, pre1_x, pre1_y, r01_pg, r01_x, r01_y, b01_pg, b01_y, post1_pg, post1_x, post1_y]`
fn a_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported_with("a", false);
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        let (pre_pg, pre_x, pre_y) = doc.find_token("PRE_01").map_or((0, -1.0, -1.0), |(p, x, y)| (p, x, y));
        let (r_pg, r_x, r_y) = doc
            .find_token("R01")
            .or_else(|| doc.find_token("A01"))
            .map_or((0, -1.0, -1.0), |(p, x, y)| (p, x, y));
        let (b_pg, _, b_y) = doc.find_token("B01").map_or((0, -1.0, -1.0), |(p, x, y)| (p, x, y));
        let (post_pg, post_x, post_y) = doc.find_token("POST_01").map_or((0, -1.0, -1.0), |(p, x, y)| (p, x, y));
        out.insert(
            name.clone(),
            vec![
                doc.page_count() as f32,
                pre_pg as f32,
                pre_x,
                pre_y,
                r_pg as f32,
                r_x,
                r_y,
                b_pg as f32,
                b_y,
                post_pg as f32,
                post_x,
                post_y,
            ],
        );
    }
    out
}

/// `[pages, p1_lines, dy]`
fn b_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported_with("b", false);
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        let p1 = &doc.pages[0].lines;
        let n = p1.len();
        let dy = if n >= 2 {
            (p1[n - 1].y0 - p1[0].y0) / (n - 1) as f32
        } else {
            -1.0
        };
        out.insert(name.clone(), vec![doc.page_count() as f32, n as f32, dy]);
    }
    out
}

/// `[pages, p1_body_y, p2_body_y]`
fn c_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported_with("c", false);
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        let p1_y = doc.find_y_on_page(1, "BODY_").unwrap_or(-1.0);
        let p2_y = doc.find_y_on_page(2, "BODY_").unwrap_or(-1.0);
        out.insert(name.clone(), vec![doc.page_count() as f32, p1_y, p2_y]);
    }
    out
}

/// `[pages, p1_lines, c3_x, c4_x, end_pg, end_y]`
fn d_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported_with("d", true);
    let mut out = BTreeMap::new();
    for (name, doc) in docs {
        let p1_lines = doc.pages.first().map_or(0, |p| p.lines.len());
        let c3_x = doc.find_token("C3R01").map_or(-1.0, |(_, x, _)| x);
        let c4_x = doc.find_token("C4R01").map_or(-1.0, |(_, x, _)| x);
        let (end_pg, _, end_y) = doc.find_token("END_MARK").map_or((0, -1.0, -1.0), |(p, x, y)| (p, x, y));
        out.insert(
            name.clone(),
            vec![
                doc.page_count() as f32,
                p1_lines as f32,
                c3_x,
                c4_x,
                end_pg as f32,
                end_y,
            ],
        );
    }
    out
}

// --- W6C-1: Page/margin-anchored floating tables ---

fn check_part_a_docs(names: &[&str], y_tol: f32, x_tol: f32) {
    let vals = a_values();
    let truth = by_doc(table("a", "word.tsv"));
    let mut wrong = Vec::new();
    for &name in names {
        let v = &vals[name];
        let w = &truth[name];
        let pages = v[0] as usize;
        let w_pages = usize_col(w, "pages");
        if pages != w_pages {
            wrong.push(format!("{name}: pages={pages} (Word 365={w_pages})"));
        }
        let w_pre_pg = usize_col(w, "pre1_pg");
        if w_pre_pg > 0 {
            let pre_pg = v[1] as usize;
            let (pre_x, pre_y) = (v[2], v[3]);
            let (w_pre_x, w_pre_y) = (f32_col(w, "pre1_x"), f32_col(w, "pre1_y"));
            if pre_pg != w_pre_pg || (pre_x - w_pre_x).abs() > x_tol || (pre_y - w_pre_y).abs() > y_tol {
                wrong.push(format!(
                    "{name}: PRE_01=p{pre_pg}({pre_x:.2},{pre_y:.2}) vs Word p{w_pre_pg}({w_pre_x:.2},{w_pre_y:.2})"
                ));
            }
        }
        let w_r_pg = usize_col(w, "r01_pg");
        if w_r_pg > 0 {
            let r_pg = v[4] as usize;
            let (r_x, r_y) = (v[5], v[6]);
            let (w_r_x, w_r_y) = (f32_col(w, "r01_x"), f32_col(w, "r01_y"));
            if r_pg != w_r_pg || (r_x - w_r_x).abs() > x_tol || (r_y - w_r_y).abs() > y_tol {
                wrong.push(format!(
                    "{name}: R01=p{r_pg}({r_x:.2},{r_y:.2}) vs Word p{w_r_pg}({w_r_x:.2},{w_r_y:.2})"
                ));
            }
        }
        let w_b_pg = usize_col(w, "b01_pg");
        if w_b_pg > 0 {
            let b_pg = v[7] as usize;
            let b_y = v[8];
            let w_b_y = f32_col(w, "b01_y");
            if b_pg != w_b_pg || (b_y - w_b_y).abs() > y_tol {
                wrong.push(format!("{name}: B01=p{b_pg} y={b_y:.2} vs Word p{w_b_pg} y={w_b_y:.2}"));
            }
        }
        let w_post_pg = usize_col(w, "post1_pg");
        if w_post_pg > 0 {
            let post_pg = v[9] as usize;
            let (post_x, post_y) = (v[10], v[11]);
            let (w_post_x, w_post_y) = (f32_col(w, "post1_x"), f32_col(w, "post1_y"));
            if post_pg != w_post_pg || (post_x - w_post_x).abs() > x_tol || (post_y - w_post_y).abs() > y_tol {
                wrong.push(format!(
                    "{name}: POST_01=p{post_pg}({post_x:.2},{post_y:.2}) vs Word p{w_post_pg}({w_post_x:.2},{w_post_y:.2})"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "W6C-1 mismatch:\n{}", wrong.join("\n"));
}

#[test]
fn w6c_1a_compat15_forward_wrap_full_and_partial() {
    check_part_a_docs(
        &[
            "wa01_page_full_above",
            "wa02_margin_full_above",
            "wa03_margin_left_above",
            "wa04_margin_right_above",
            "wa05_margin_center_above",
            "wa06_margin_mid_full_above",
        ],
        2.5,
        2.5,
    );
}

#[test]
fn w6c_1b_compat12_14_pushes_table_below_preceding() {
    check_part_a_docs(&["wa07_compat12_full_above", "wa08_compat14_left_above"], 2.5, 2.5);
}

#[test]
fn w6c_1c_multipage_page_floats_and_continuation() {
    check_part_a_docs(
        &[
            "wa09_multipage_two_floats",
            "wa10_pre_plus_multipage_full",
            "wa11_multipage_header_row_pre",
        ],
        2.5,
        2.5,
    );
}

#[test]
fn w6c_1_guards_vert_text_nonoverlap_and_multipage_partial() {
    let guards = [
        "wa12_guard_vert_text",
        "wa13_guard_nonoverlap",
        "wa14_guard_multipage_partial_wrap",
    ];
    check_part_a_docs(&guards, 2.5, 2.5);
    same_as_today("a", &a_values(), &guards);
}

// --- W6C-2: w:docGrid + atLeast=0 Windows Word 365 non-regression guards ---

#[test]
fn w6c_2_guards_docgrid_atleast0_windows_word365_parity() {
    let vals = b_values();
    let truth = by_doc(table("b", "word.tsv"));
    let all_keys: Vec<&str> = truth.keys().map(String::as_str).collect();
    let mut wrong = Vec::new();
    for (name, w) in &truth {
        let v = &vals[name];
        let pages = v[0] as usize;
        let p1_lines = v[1] as usize;
        let dy = v[2];
        let w_pages = usize_col(w, "pages");
        let w_p1 = usize_col(w, "p1_lines");
        let w_dy = f32_col(w, "dy");
        if pages != w_pages || p1_lines != w_p1 || (dy - w_dy).abs() > 0.35 {
            wrong.push(format!(
                "{name}: pages={pages} p1={p1_lines} dy={dy:.2} vs Word pages={w_pages} p1={w_p1} dy={w_dy:.2}"
            ));
        }
    }
    assert!(wrong.is_empty(), "W6C-2 guard mismatch:\n{}", wrong.join("\n"));
    same_as_today("b", &vals, &all_keys);
}

// --- W6C-3: Header expansion Windows Word 365 non-regression guards ---

#[test]
fn w6c_3_guards_header_expansion_windows_word365_parity() {
    let vals = c_values();
    let truth = by_doc(table("c", "word.tsv"));
    let all_keys: Vec<&str> = truth.keys().map(String::as_str).collect();
    let mut wrong = Vec::new();
    for (name, w) in &truth {
        let v = &vals[name];
        let pages = v[0] as usize;
        let p1_y = v[1];
        let p2_y = v[2];
        let w_pages = usize_col(w, "pages");
        let w_p1 = f32_col(w, "p1_body_y");
        let w_p2 = f32_col(w, "p2_body_y");
        if pages != w_pages || (p1_y - w_p1).abs() > 1.5 || (p2_y - w_p2).abs() > 1.5 {
            wrong.push(format!(
                "{name}: pages={pages} p1_y={p1_y:.2} p2_y={p2_y:.2} vs Word pages={w_pages} p1_y={w_p1:.2} p2_y={w_p2:.2}"
            ));
        }
    }
    assert!(wrong.is_empty(), "W6C-3 guard mismatch:\n{}", wrong.join("\n"));
    same_as_today("c", &vals, &all_keys);
}

// --- W6C-4a: hint="eastAsia" slot Windows Word 365 non-regression guards ---

#[test]
fn w6c_4a_guards_hint_eastasia_slot_windows_word365_parity() {
    let guards = [
        "wd01_hint_ea_cyrillic_arialblack",
        "wd02_hint_ea_cyrillic_no_ea_attr",
        "wd03_hint_ea_greek_arialblack",
        "wd04_hint_ea_latin_ext_arialblack",
        "wd05_guard_no_hint_cyrillic",
    ];
    let vals = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();
    for &name in &guards {
        let v = &vals[name];
        let w = &truth[name];
        let pages = v[0] as usize;
        let p1_lines = v[1] as usize;
        let end_pg = v[4] as usize;
        let end_y = v[5];
        let w_pages = usize_col(w, "pages");
        let w_p1 = usize_col(w, "p1_lines");
        let w_end_pg = usize_col(w, "end_pg");
        let w_end_y = f32_col(w, "end_y");
        if pages != w_pages || p1_lines != w_p1 || end_pg != w_end_pg || (end_y - w_end_y).abs() > 2.5 {
            wrong.push(format!(
                "{name}: pages={pages} p1={p1_lines} end=p{end_pg}({end_y:.2}) vs Word pages={w_pages} p1={w_p1} end=p{w_end_pg}({w_end_y:.2})"
            ));
        }
    }
    assert!(wrong.is_empty(), "W6C-4a guard mismatch:\n{}", wrong.join("\n"));
    same_as_today("d", &vals, &guards);
}

// --- W6C-4b: Auto-layout table gridSpan tcW < sum(spanned gridCols) ---

fn check_part_d_tables(names: &[&str]) {
    let vals = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();
    for &name in names {
        let v = &vals[name];
        let w = &truth[name];
        let pages = v[0] as usize;
        let c3_x = v[2];
        let c4_x = v[3];
        let end_pg = v[4] as usize;
        let end_y = v[5];
        let w_pages = usize_col(w, "pages");
        let w_c3_x = f32_col(w, "c3_x");
        let w_c4_x = f32_col(w, "c4_x");
        let w_end_pg = usize_col(w, "end_pg");
        let w_end_y = f32_col(w, "end_y");
        if pages != w_pages
            || (c3_x - w_c3_x).abs() > 2.5
            || (c4_x - w_c4_x).abs() > 2.5
            || end_pg != w_end_pg
            || (end_y - w_end_y).abs() > 4.0
        {
            wrong.push(format!(
                "{name}: pages={pages} c3_x={c3_x:.2} c4_x={c4_x:.2} end=p{end_pg}({end_y:.2}) vs Word pages={w_pages} c3_x={w_c3_x:.2} c4_x={w_c4_x:.2} end=p{w_end_pg}({w_end_y:.2})"
            ));
        }
    }
    assert!(wrong.is_empty(), "W6C-4b mismatch:\n{}", wrong.join("\n"));
}

#[test]
fn w6c_4b_auto_table_gridspan_tcw_smaller_than_gridcols() {
    check_part_d_tables(&[
        "wd06_dxa_gs_tracked_multipage",
        "wd07_dxa_gs_clean_multipage",
        "wd08_auto_gs_clean_multipage",
    ]);
}

#[test]
fn w6c_4b_compat12_and_mixed_row_spans() {
    check_part_d_tables(&[
        "wd09_compat12_gs_tracked_multipage",
        "wd10_mixed_row_gridspans_tracked",
    ]);
}

#[test]
fn w6c_4b_guards_fixed_matching_grid_and_tracked_rows() {
    let guards = [
        "wd11_guard_fixed_layout",
        "wd12_guard_matching_grid",
        "wd13_guard_nogs_grid_gt_tcw",
        "wd14_guard_tracked_del_rows",
    ];
    check_part_d_tables(&guards);
    same_as_today("d", &d_values(), &guards);
}

// --- Fixture coverage check ---

#[test]
fn all_fixtures_and_truth_rows_are_covered() {
    for (part, expected) in [("a", 14usize), ("b", 10), ("c", 10), ("d", 14)] {
        let docx_count = std::fs::read_dir(part_dir(part))
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "docx"))
            .count();
        let word_rows = table(part, "word.tsv").len();
        let golden_rows = golden(part).len();
        assert_eq!(docx_count, expected, "{part} docx count");
        assert_eq!(word_rows, expected, "{part} word.tsv row count");
        assert_eq!(golden_rows, expected, "{part} golden row count");
    }
}

#[test]
#[ignore = "run with IBIS_400_WRITE_GOLDEN=1 to record this OS baseline golden"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_golden("a", &a_values());
    write_golden("b", &b_values());
    write_golden("c", &c_values());
    write_golden("d", &d_values());
}
