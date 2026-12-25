// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Windows and common Wave 2:
//! - W2-A: `<w:tcW>` exceeding `<w:tblGrid>` when `<w:tblW>` is omitted / `nil` / `auto`
//!         (while keeping `PreferredWidth::Fixed` / `Pct` / `tcW < gridCol` guards intact).
//! - W2-B: vertical-merge (`<w:vMerge>`) row splitting across pages at paragraph boundaries
//!         (while keeping `<w:cantSplit/>`, `<w:trHeight w:hRule="exact"/>`, and short-fit guards intact).
//! - W2-C: floating table vertical position & bottom-margin clamp for `vertAnchor="page"|"margin"`
//!         (`H_cap = pgH - mt - 2*mb`, `top = raw_top.min(text.bottom - p1_h)`)
//!         (while keeping `vertAnchor="text"`, large-margin non-shift boundary, and non-overflowing guards intact).
//!
//! Design: `tasks/doc/test-design/issue-400-win-wave2.md`.
//! Fixtures: `test/fixtures/issue400-win-wave2/{a,b,c}/` (`scripts/gen-issue400-win-wave2-fixtures.py`).
//! Truth values: `word.tsv` measured with real Windows Word 365 COM.
//! Baseline goldens: `golden.<os>.tsv`, written via:
//! `IBIS_400_WRITE_GOLDEN=1 python scripts/cargo-shim/cargo test --release -p ibis-office-app --test issue400_win_wave2 -- --ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::scene::DisplayCmd;
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn part_dir(part: &str) -> PathBuf {
    root().join("test/fixtures/issue400-win-wave2").join(part)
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

struct PageGeometry {
    lines: Vec<Line>,
    vlines_x: Vec<f32>,
    hlines_y: Vec<f32>,
    hlines_y1: Vec<f32>,
}

fn dedup_sorted(mut vals: Vec<f32>, tol: f32) -> Vec<f32> {
    vals.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f32> = Vec::new();
    for v in vals {
        if out.last().is_none_or(|&prev| v - prev > tol) {
            out.push(v);
        }
    }
    out
}

fn read_pdf_geometry(pdf: Vec<u8>) -> Vec<PageGeometry> {
    let mut container = PdfContainer::from_bytes(pdf).expect("PDF opens");
    let page_infos = ibis_pdf::scene::collect_pages(&mut container).expect("PDF pages");
    page_infos
        .iter()
        .enumerate()
        .map(|(page, info)| {
            let scene = interpret::interpret_page_scene(&mut container, page).expect("interpret page");
            let page_h = info.media_box.height().abs();

            // Group non-whitespace glyphs into visual text lines.
            let mut lines: Vec<Line> = Vec::new();
            for c in scene.text_index.chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
                match lines.iter_mut().find(|l| (l.y1 - c.rect_pt.y1).abs() < 1.0) {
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

            // Extract vertical and horizontal table border segments from display commands.
            let mut vxs = Vec::new();
            let mut hys = Vec::new();
            let mut hy1s = Vec::new();
            let mut consider_rect = |r: ibis_pdf::PdfRect| {
                let w = (r.x1 - r.x0).abs();
                let h = (r.y1 - r.y0).abs();
                let x0 = r.x0.min(r.x1);
                let y0 = r.y0.min(r.y1);
                let y1 = r.y0.max(r.y1);
                if h > 10.0 && w < 1.5 && x0 > 1.0 {
                    vxs.push((r.x0 + r.x1) * 0.5);
                }
                if w > 50.0 && h < 1.5 && y0 > 1.0 && y1 < page_h - 1.0 {
                    hys.push(y0);
                    hy1s.push(y1);
                }
            };
            for cmd in &scene.display_list {
                match cmd {
                    DisplayCmd::DrawRect { rect, fill_rgba: Some(_) } => consider_rect(*rect),
                    DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. }
                        if fill_rgba.is_some() || stroke_rgba.is_some() =>
                    {
                        consider_rect(*bounds);
                    }
                    _ => {}
                }
            }

            PageGeometry {
                lines,
                vlines_x: dedup_sorted(vxs, 0.4),
                hlines_y: dedup_sorted(hys, 0.4),
                hlines_y1: dedup_sorted(hy1s, 0.4),
            }
        })
        .collect()
}

fn exported(part: &'static str) -> &'static BTreeMap<String, Vec<PageGeometry>> {
    static PARTS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<&'static str, &'static BTreeMap<String, Vec<PageGeometry>>>>> =
        std::sync::OnceLock::new();
    let mut parts = PARTS.get_or_init(Default::default).lock().unwrap();
    if let Some(done) = parts.get(part) {
        return done;
    }
    let dir = root().join("target/issue400-win-wave2").join(part);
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
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice"))
            .env("IBIS_SETTINGS_DIR", &settings)
            .env("IBIS_NO_SINGLE_INSTANCE", "1")
            .args(["--export", "pdf", "--out-dir"])
            .arg(&dir)
            .arg(&doc)
            .output()
            .expect("ibisOffice runs");
        assert!(done.status.success(), "{}: {}", doc.display(), String::from_utf8_lossy(&done.stderr));
        let stem = doc.file_stem().unwrap().to_string_lossy().to_string();
        let pdf_bytes = std::fs::read(dir.join(format!("{stem}.pdf"))).expect("PDF written");
        out.insert(stem, read_pdf_geometry(pdf_bytes));
    }
    let leaked: &'static BTreeMap<String, Vec<PageGeometry>> = Box::leak(Box::new(out));
    parts.insert(part, leaked);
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
            (Some(a), Some(b)) if a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.1)
        );
        if !same {
            wrong.push(format!("{k}: now {:?}, today {:?}", now.get(k), today.get(k)));
        }
    }
    assert!(!keys.is_empty());
    assert!(wrong.is_empty(), "{} of {} unlike baseline golden:\n{}", wrong.len(), keys.len(), wrong.join("\n"));
}

// --- W2-A: <w:tcW> vs <w:tblGrid> under <w:tblW> ---

/// For each W2-A document: `[col0_w, col1_w, ..., total_w]` measured from vertical table borders (pt).
fn a_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("a");
    let mut out = BTreeMap::new();
    for (name, pages) in docs {
        let xs = &pages[0].vlines_x;
        assert!(xs.len() >= 2, "{name}: expected >=2 vertical border lines, got {xs:?}");
        let mut widths: Vec<f32> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        widths.push(xs[xs.len() - 1] - xs[0]);
        out.insert(name.clone(), widths);
    }
    out
}

fn check_a_against_word(doc_ids: &[&str], tol_pt: f32) {
    let values = a_values();
    let truth = by_doc(table("a", "word.tsv"));
    let mut wrong = Vec::new();
    for &doc in doc_ids {
        let got = &values[doc];
        let row = &truth[doc];
        let mut want: Vec<f32> = row["col_widths_pt"].split(',').map(|s| s.parse().unwrap()).collect();
        want.push(row["total_pt"].parse().unwrap());
        let ok = got.len() == want.len() && got.iter().zip(&want).all(|(g, w)| (g - w).abs() <= tol_pt);
        if !ok {
            wrong.push(format!("{doc}: got {got:?}, Word 365 {want:?} (tol {tol_pt} pt)"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} W2-A docs mismatched Word 365:\n{}", wrong.len(), doc_ids.len(), wrong.join("\n"));
}

/// TW2A1 (RA1): when `<w:tblW>` is omitted, `nil`, or `auto` (with or without `tblLayout="fixed"`,
/// `compatMode` 14 or 15, multi-column or single-column), `<w:tcW>` exceeding `<w:gridCol>` is respected.
#[test]
fn tw2a1_omitted_nil_auto_tblw_respects_tcw_over_grid() {
    check_a_against_word(
        &[
            "wa01-omitted-tcw-gt-grid-m15",
            "wa02-omitted-tcw-gt-grid-m14",
            "wa03-nil-tcw-gt-grid-m15",
            "wa04-auto-tcw-gt-grid-m15",
            "wa05-auto-tcw-gt-grid-m14",
            "wa06-auto-fixedlayout-tcw-gt-grid-m15",
            "wa14-omitted-single-col-tcw-gt-grid-m15",
        ],
        1.0,
    );
}

/// TW2A2 (RA2, RA3): omitted `<w:tblW>` with `sum(tcW) > body width`, mixed `tcW > grid` / `tcW < grid`,
/// and `gridSpan` merged cells match Word 365 widths.
#[test]
fn tw2a2_omitted_tblw_over_body_mixed_and_gridspan() {
    check_a_against_word(
        &[
            "wa07-omitted-tcw-over-body-m15",
            "wa08-omitted-mixed-tcw-grid-m15",
            "wa09-omitted-gridspan-tcw-gt-grid-m15",
        ],
        1.0,
    );
}

/// TW2A3 (RA4, RA5 — non-regression guard): explicit Fixed `<w:tblW w:type="dxa">` (`620ac96382`),
/// percentage `<w:tblW w:type="pct">`, and `auto` with `tcW < gridCol` match Word 365.
#[test]
fn tw2a3_fixed_pct_and_tcw_lt_grid_guards() {
    check_a_against_word(
        &[
            "wa10-fixed-tblw-tcw-gt-grid-m15",
            "wa11-fixed-tblw-tcw-lt-grid-m15",
            "wa12-pct-tblw-tcw-gt-grid-m15",
            "wa13-auto-tcw-lt-grid-m15",
        ],
        1.0,
    );
}

/// TW2A4 (RA4, RA5 — baseline golden guard): untouched W2-A guard cases keep today's widths.
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw2a4_untouched_a_cases_keep_baseline_golden() {
    let values = a_values();
    same_as_today(
        "a",
        &values,
        &[
            "wa10-fixed-tblw-tcw-gt-grid-m15",
            "wa11-fixed-tblw-tcw-lt-grid-m15",
            "wa12-pct-tblw-tcw-gt-grid-m15",
            "wa13-auto-tcw-lt-grid-m15",
        ],
    );
}

// --- W2-B: vertical-merge (<w:vMerge>) row splitting ---

/// For each W2-B document: `[pages, p1_has_table, p1_b_count, p2_has_hdr, p2_b_count, p2_has_cont]`.
fn b_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("b");
    let mut out = BTreeMap::new();
    for (name, pages) in docs {
        let tokens = |pi: usize| -> Vec<String> {
            pages
                .get(pi)
                .map(|pg| {
                    pg.lines
                        .iter()
                        .map(|l| l.text())
                        .filter(|t| !t.is_empty() && !t.starts_with("Filler"))
                        .collect()
                })
                .unwrap_or_default()
        };
        let p1 = tokens(0);
        let p2 = tokens(1);
        let p1_has_tbl = usize::from(p1.iter().any(|t| {
            t.contains("HDR_") || t.contains("VM_") || t.contains("B_") || t.contains("CONT_")
        }));
        let p1_b = p1.iter().filter(|t| t.contains("B_")).count();
        let p2_hdr = usize::from(p2.iter().any(|t| t.contains("HDR_")));
        let p2_b = p2.iter().filter(|t| t.contains("B_")).count();
        let p2_cont = usize::from(p2.iter().any(|t| t.contains("CONT_")));
        out.insert(
            name.clone(),
            vec![pages.len() as f32, p1_has_tbl as f32, p1_b as f32, p2_hdr as f32, p2_b as f32, p2_cont as f32],
        );
    }
    out
}

fn check_b_against_word(doc_ids: &[&str]) {
    let values = b_values();
    let truth = by_doc(table("b", "word.tsv"));
    let mut wrong = Vec::new();
    for &doc in doc_ids {
        let g = &values[doc];
        let r = &truth[doc];
        let want_pages: f32 = r["pages"].parse().unwrap();
        let want_p1_tbl: f32 = r["p1_has_table"].parse().unwrap();
        let want_p1_b: f32 = r["p1_b_count"].parse().unwrap();
        let want_p2_hdr: f32 = r["p2_has_hdr"].parse().unwrap();
        let want_p2_b: f32 = r["p2_b_count"].parse().unwrap();
        let want_p2_cont: f32 = r["p2_has_cont"].parse().unwrap();

        let split_ok = if want_p1_b > 0.0 && want_p2_b > 0.0 {
            // Must actually split across page 1 and page 2, preserving total B_ count and splitting near Word's line count (±2 lines).
            g[2] > 0.0
                && g[4] > 0.0
                && (g[2] + g[4] - (want_p1_b + want_p2_b)).abs() < 0.5
                && (g[2] - want_p1_b).abs() <= 2.0
        } else {
            (g[2] - want_p1_b).abs() < 0.5 && (g[4] - want_p2_b).abs() < 0.5
        };
        let ok = (g[0] - want_pages).abs() < 0.5
            && (g[1] - want_p1_tbl).abs() < 0.5
            && (g[3] - want_p2_hdr).abs() < 0.5
            && (g[5] - want_p2_cont).abs() < 0.5
            && split_ok;
        if !ok {
            wrong.push(format!(
                "{doc}: got [pages={}, p1_tbl={}, p1_b={}, p2_hdr={}, p2_b={}, p2_cont={}], \
                 Word 365 [pages={want_pages}, p1_tbl={want_p1_tbl}, p1_b={want_p1_b}, p2_hdr={want_p2_hdr}, p2_b={want_p2_b}, p2_cont={want_p2_cont}]",
                g[0], g[1], g[2], g[3], g[4], g[5]
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {} W2-B docs mismatched Word 365:\n{}", wrong.len(), doc_ids.len(), wrong.join("\n"));
}

/// TW2B1 (RB1): `vMerge` rows (both-cols tall m15/m14, col1-tall with `vAlign` top/center/bottom and `atLeast`)
/// split across page 1 and page 2 at paragraph boundaries and repeat `<w:tblHeader/>` on page 2.
#[test]
fn tw2b1_vmerge_row_splits_across_pages_with_header_repeat() {
    check_b_against_word(&[
        "wb01-vmerge-both-cols-tall-m15",
        "wb02-vmerge-both-cols-tall-m14",
        "wb03-vmerge-col1-tall-valign-top-m15",
        "wb04-vmerge-valign-center-atleast-m15",
        "wb05-vmerge-valign-bottom-m15",
    ]);
}

/// TW2B2 (RB1): 3-row `vMerge` without `<w:tblHeader/>` and `vMerge` combined with `<w:gridSpan w:val="2"/>`
/// also split cleanly across pages.
#[test]
fn tw2b2_vmerge_no_header_3rows_and_gridspan_split() {
    check_b_against_word(&[
        "wb06-vmerge-no-header-3rows-m15",
        "wb07-vmerge-gridspan-tall-m15",
    ]);
}

/// TW2B3 (RB2, RB3, RB4 — non-regression guards): `<w:cantSplit/>` and `<w:trHeight w:hRule="exact"/>`
/// MUST NOT split `vMerge` rows, and short fitting `vMerge` tables stay on page 1.
#[test]
fn tw2b3_vmerge_cantsplit_exact_height_and_short_fit_guards() {
    check_b_against_word(&[
        "wb08-vmerge-cantsplit-guard-m15",
        "wb09-vmerge-exact-height-guard-m15",
        "wb10-vmerge-fits-page1-guard-m15",
    ]);
}

/// TW2B4 (RB2–RB4 — baseline golden guard): untouched W2-B guard cases keep today's layout.
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw2b4_untouched_b_cases_keep_baseline_golden() {
    let values = b_values();
    same_as_today(
        "b",
        &values,
        &[
            "wb08-vmerge-cantsplit-guard-m15",
            "wb09-vmerge-exact-height-guard-m15",
            "wb10-vmerge-fits-page1-guard-m15",
        ],
    );
}

// --- W2-C: Floating table vertical position & bottom-margin clamp ---

/// For each W2-C document: `[pages, p1_top_border_y, p1_bot_border_y, p1_first_text_y0]`.
fn c_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("c");
    let mut out = BTreeMap::new();
    for (name, pages) in docs {
        let pg0 = &pages[0];
        let p1_top = pg0.hlines_y.first().copied().unwrap_or(0.0);
        let p1_bot = pg0.hlines_y1.last().copied().unwrap_or(0.0);
        let p1_first_y = pg0.lines.first().map(|l| l.y0).unwrap_or(0.0);
        out.insert(name.clone(), vec![pages.len() as f32, p1_top, p1_bot, p1_first_y]);
    }
    out
}

fn check_c_against_word(doc_ids: &[&str], top_tol_pt: f32) {
    let values = c_values();
    let truth = by_doc(table("c", "word.tsv"));
    let cases = by_doc(table("c", "cases.tsv"));
    let mut wrong = Vec::new();
    for &doc in doc_ids {
        let g = &values[doc];
        let r = &truth[doc];
        let c = &cases[doc];
        let want_pages: f32 = r["pages"].parse().unwrap();
        let want_top: f32 = r["p1_top_pt"].parse().unwrap();
        let pg_h_pt: f32 = c["pgH_dxa"].parse::<f32>().unwrap() / 20.0;
        let mb_pt: f32 = c["mb_dxa"].parse::<f32>().unwrap() / 20.0;
        let text_bottom = pg_h_pt - mb_pt;

        let pages_ok = (g[0] - want_pages).abs() < 0.5;
        let top_ok = (g[1] - want_top).abs() <= top_tol_pt;
        // On compat=15, p1 bottom must stay at or above text_bottom (within border/rounding tolerance).
        let bot_ok = c["compat"] != "15" || g[2] <= text_bottom + 2.0;
        if !(pages_ok && top_ok && bot_ok) {
            wrong.push(format!(
                "{doc}: got [pages={}, p1_top={:.2}, p1_bot={:.2}], Word 365 [pages={want_pages}, p1_top={want_top:.2}] \
                 (text_bottom={text_bottom:.2}, tol={top_tol_pt} pt)",
                g[0], g[1], g[2]
            ));
        }
    }
    assert!(wrong.is_empty(), "{} of {} W2-C docs mismatched Word 365:\n{}", wrong.len(), doc_ids.len(), wrong.join("\n"));
}

/// TW2C1 (RC1): overflowing floating tables with `vertAnchor="page"` or `vertAnchor="margin"`
/// (`compatMode` 14 and 15, `tblpY=114pt` and `tblpY=200pt`) clamp upward to `top = raw_top.min(text.bottom - p1_h)`
/// with page-1 height capped by `H_cap = pgH - mt - 2*mb`.
#[test]
fn tw2c1_floating_table_page_and_margin_anchor_clamp_upward() {
    check_c_against_word(
        &[
            "wc01-page-4x11auto-y114-m15",
            "wc02-margin-4x11auto-y114-m15",
            "wc03-page-4x11auto-y114-m14",
            "wc04-page-5x10exact-y114-mb36-m15",
            "wc05-page-5x10exact-y200-mb36-m15",
        ],
        3.0,
    );
}

/// TW2C2 (RC1, RC3): floating table clamp tracks shorter page height (`pgH=562pt`) and applies to
/// a single giant row exceeding `H_cap` (`1x50exact = 600pt`).
#[test]
fn tw2c2_floating_table_pgh_scaling_and_giant_single_row_clamp() {
    check_c_against_word(
        &[
            "wc06-page-5x10exact-y114-pgh562-m15",
            "wc08-page-1x50exact-y114-mb36-m15",
        ],
        3.0,
    );
}

/// TW2C3 (RC2, RC4, RC5 — non-regression & boundary guards):
/// - `wc07` (`mb=72pt`, `H_cap=432pt`, `text_bottom - p1_h > raw_top`): stays at `raw_top = 114pt`.
/// - `wc09` (`vertAnchor="text"`): does NOT clamp upward (stays at `114pt`).
/// - `wc10` / `wc11` (short non-overflowing `page` / `margin` floating tables): stay on 1 page at `114pt`.
#[test]
fn tw2c3_floating_table_text_anchor_large_mb_and_no_overflow_guards() {
    check_c_against_word(
        &[
            "wc07-page-5x10exact-y114-mb72-m15",
            "wc09-text-4x11auto-y114-guard-m15",
            "wc10-page-no-overflow-guard-m15",
            "wc11-margin-no-overflow-guard-m15",
        ],
        1.5,
    );
}

/// TW2C4 (RC2, RC4, RC5 — baseline golden guard): untouched W2-C guard cases keep today's positions.
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw2c4_untouched_c_cases_keep_baseline_golden() {
    let values = c_values();
    same_as_today(
        "c",
        &values,
        &[
            "wc07-page-5x10exact-y114-mb72-m15",
            "wc09-text-4x11auto-y114-guard-m15",
            "wc10-page-no-overflow-guard-m15",
            "wc11-margin-no-overflow-guard-m15",
        ],
    );
}

/// Fixture completeness guard: ensures every fixture listed in `cases.tsv` and `word.tsv` exists.
#[test]
fn the_fixtures_cover_the_design() {
    let a_cases = table("a", "cases.tsv");
    let a_word = table("a", "word.tsv");
    assert_eq!(a_cases.len(), 14);
    assert_eq!(a_word.len(), 14);

    let b_cases = table("b", "cases.tsv");
    let b_word = table("b", "word.tsv");
    assert_eq!(b_cases.len(), 10);
    assert_eq!(b_word.len(), 10);

    let c_cases = table("c", "cases.tsv");
    let c_word = table("c", "word.tsv");
    assert_eq!(c_cases.len(), 11);
    assert_eq!(c_word.len(), 11);

    for (part, rows) in [("a", &a_cases), ("b", &b_cases), ("c", &c_cases)] {
        for r in rows {
            let p = part_dir(part).join(format!("{}.docx", r["doc"]));
            assert!(p.exists(), "missing fixture {}", p.display());
        }
    }
}

/// Writes this OS's baseline goldens (`golden.<os>.tsv`) for all three Wave 2 parts.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_golden("a", &a_values());
    write_golden("b", &b_values());
    write_golden("c", &c_values());
}
