// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Windows and common Wave 3:
//! - W3-A: `Aptos` / `Aptos Display` with `<w:altName w:val="Arial"|"Calibri"/>` must preserve Aptos metrics
//!         (while non-Office missing fonts with `altName` and installed fonts keep their existing behavior).
//! - W3-B: `<w:name w:val="Normal"/>` without `w:default="1"` acts as the default paragraph style
//!         (while explicit `w:default="1"`, standard `Normal`, and no-Normal/no-default documents keep baseline).
//! - W3-C: `word_missing_stand_ins` missing-font fallbacks: Big5 `charset="88"` (`roman` -> `PMingLiU`,
//!         other -> `Microsoft JhengHei`) and Arabic/Hebrew `charset="B2"/"B1"` or `csb0` bit 6/5 ->
//!         `Times New Roman` (while `Myriad Pro` + `altName="Segoe UI"` and Western `roman` -> `Cambria` stay intact).
//! - W3-D: Part A adjacent `</w:tbl><w:tbl>` merging (direct, bookmark, commentRange, differing borders/look,
//!         auto `T1`, deleted `T2` rows vs `<w:p/>`, deleted `<w:p>`, floating `T1`/`T2` guards) and
//!         Part B `<w:tblPrChange><w:tblLayout w:type="fixed"/>` gated by `<w:tcPrChange>` / `<w:trPrChange>`
//!         (vs lone `tblPrChange` and empty `tblPrChange` guards).
//!
//! Design: `tasks/doc/test-design/issue-400-win-wave3.md`.
//! Fixtures: `test/fixtures/issue400-win-wave3/{a,b,c,d}/` (`scripts/gen-issue400-win-wave3-fixtures.py`).
//! Truth values: `word.tsv` measured with real Windows Word 365 COM.
//! Baseline goldens: `golden.<os>.tsv`, written via:
//! `IBIS_400_WRITE_GOLDEN=1 python scripts/cargo-shim/cargo test --release -p ibis-office-app --test issue400_win_wave3 -- --ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use ibis_pdf::scene::DisplayCmd;
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn part_dir(part: &str) -> PathBuf {
    root().join("test/fixtures/issue400-win-wave3").join(part)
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
    x0: f32,
    x1: f32,
    y0: f32,
    y1: f32,
    chars: Vec<CharBox>,
}

impl Line {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
    fn width(&self) -> f32 {
        (self.x1 - self.x0).max(0.0)
    }
    fn mid_y(&self) -> f32 {
        (self.y0 + self.y1) * 0.5
    }
}

struct PdfDocInfo {
    base_fonts: Vec<String>,
    lines: Vec<Line>,
    /// Vertical border segments `(y0, y1, x_mid)`.
    vsegs: Vec<(f32, f32, f32)>,
    /// Unique horizontal border `y0` positions.
    hlines_y: Vec<f32>,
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

/// Extract embedded `/BaseFont` names directly from PDF dictionary tokens (subset tag `ABCDEF+` stripped).
fn extract_base_fonts(pdf: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(pdf);
    let mut out = Vec::new();
    let mut rest = text.as_ref();
    while let Some(pos) = rest.find("/BaseFont") {
        rest = &rest[pos + "/BaseFont".len()..];
        let trimmed = rest.trim_start();
        if let Some(after_slash) = trimmed.strip_prefix('/') {
            let end = after_slash
                .find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '<' | '>' | '[' | ']' | '(' | ')' | '{' | '}'))
                .unwrap_or(after_slash.len());
            let raw = &after_slash[..end];
            let name = raw.split_once('+').map_or(raw, |(_, n)| n).to_string();
            if !name.is_empty() && !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out.sort();
    out
}

fn read_pdf_info(pdf: Vec<u8>) -> PdfDocInfo {
    let base_fonts = extract_base_fonts(&pdf);
    let mut container = PdfContainer::from_bytes(pdf).expect("PDF opens");
    let page_infos = ibis_pdf::scene::collect_pages(&mut container).expect("PDF pages");
    let page_h = page_infos[0].media_box.height().abs();
    let scene = interpret::interpret_page_scene(&mut container, 0).expect("interpret page 0");

    let mut lines: Vec<Line> = Vec::new();
    for c in scene.text_index.chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
        match lines.iter_mut().find(|l| (l.y1 - c.rect_pt.y1).abs() < 1.5) {
            Some(l) => {
                l.x0 = l.x0.min(c.rect_pt.x0);
                l.x1 = l.x1.max(c.rect_pt.x1);
                l.y0 = l.y0.min(c.rect_pt.y0);
                l.chars.push(c);
            }
            None => lines.push(Line {
                x0: c.rect_pt.x0,
                x1: c.rect_pt.x1,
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

    let mut vsegs = Vec::new();
    let mut hys = Vec::new();
    let mut consider_rect = |r: ibis_pdf::PdfRect| {
        let w = (r.x1 - r.x0).abs();
        let h = (r.y1 - r.y0).abs();
        let x0 = r.x0.min(r.x1);
        let y0 = r.y0.min(r.y1);
        let y1 = r.y0.max(r.y1);
        // Exclude the left-margin revision change bar (`x = 18.0..18.72 pt`); all `d/` tables start at `margin_left = 36.0 pt` (Commander approved 2026-12-21).
        if h > 10.0 && w < 1.5 && x0 > 30.0 {
            vsegs.push((y0, y1, (r.x0 + r.x1) * 0.5));
        }
        if w > 50.0 && h < 1.5 && y0 > 1.0 && y1 < page_h - 1.0 {
            hys.push(y0);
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

    PdfDocInfo {
        base_fonts,
        lines,
        vsegs,
        hlines_y: dedup_sorted(hys, 0.4),
    }
}

fn exported(part: &'static str) -> &'static BTreeMap<String, PdfDocInfo> {
    static PARTS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<&'static str, &'static BTreeMap<String, PdfDocInfo>>>> =
        std::sync::OnceLock::new();
    let mut parts = PARTS.get_or_init(Default::default).lock().unwrap();
    if let Some(done) = parts.get(part) {
        return done;
    }
    let dir = root().join("target/issue400-win-wave3").join(part);
    let _ = std::fs::remove_dir_all(&dir);
    let settings = dir.join("settings");
    std::fs::create_dir_all(&settings).unwrap();
    let cases = by_doc(table(part, "cases.tsv"));
    let mut docs: Vec<PathBuf> = std::fs::read_dir(part_dir(part))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "docx"))
        .collect();
    docs.sort();
    let mut out = BTreeMap::new();
    for doc in docs {
        let stem = doc.file_stem().unwrap().to_string_lossy().to_string();
        let print_markup = cases.get(&stem).and_then(|r| r.get("print_markup")).is_some_and(|v| v == "1");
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
        out.insert(stem, read_pdf_info(pdf_bytes));
    }
    let leaked: &'static BTreeMap<String, PdfDocInfo> = Box::leak(Box::new(out));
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

fn font_matches(fonts: &[String], token: &str) -> bool {
    let needle = token.to_ascii_lowercase().replace(' ', "");
    fonts.iter().any(|f| f.to_ascii_lowercase().replace([' ', '-'], "").contains(&needle))
}

fn font_matches_any(fonts: &[String], tokens: &[&str]) -> bool {
    tokens.iter().any(|t| font_matches(fonts, t))
}

/// Metric-equivalent family names for Times New Roman across Windows/macOS/Linux (`typeface_lookup.rs`).
const TNR_NAMES: &[&str] = &["TimesNewRoman", "LiberationSerif", "Tinos"];
/// Metric-equivalent family names for Arial across Windows/macOS/Linux (`typeface_lookup.rs`).
const ARIAL_NAMES: &[&str] = &["Arial", "LiberationSans", "Arimo", "Helvetica"];

/// `[w0_pt, y_span_pt, line_count]` for text-metric Wave 3 parts (`a` and `c`).
fn line_span_values(part: &'static str) -> BTreeMap<String, Vec<f32>> {
    let docs = exported(part);
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let w0 = info.lines.first().map(|l| l.width()).unwrap_or(0.0);
        let y_span = if info.lines.len() >= 2 {
            info.lines.last().unwrap().y1 - info.lines.first().unwrap().y1
        } else {
            0.0
        };
        out.insert(name.clone(), vec![w0, y_span, info.lines.len() as f32]);
    }
    out
}

// --- W3-A: Aptos + altName="Arial" ---

/// TW3A1 (RA1): `Aptos` + `altName="Arial"`, `Aptos Display` + `altName="Arial"`, and `Aptos` + `altName="Calibri"`
/// must NOT redirect to `Arial` / `Calibri`; they must keep Aptos metrics matching `wa04-ref-aptos-no-altname` and Word 365.
#[test]
fn tw3a1_aptos_with_altname_keeps_aptos_metrics() {
    let docs = exported("a");
    let values = line_span_values("a");
    let truth = by_doc(table("a", "word.tsv"));
    let ref_v = &values["wa04-ref-aptos-no-altname"];
    let mut wrong = Vec::new();

    for doc in ["wa01-aptos-altname-arial", "wa03-aptos-altname-calibri"] {
        let v = &values[doc];
        let fonts = &docs[doc].base_fonts;
        // Must match the no-altName Aptos reference within 0.5 pt on both line width and 10-line pitch.
        let matches_ref = (v[0] - ref_v[0]).abs() <= 0.5 && (v[1] - ref_v[1]).abs() <= 0.5;
        let not_arial = !font_matches_any(fonts, ARIAL_NAMES);
        if !(matches_ref && not_arial) {
            wrong.push(format!(
                "{doc}: got w0={:.2}, y_span={:.2}, fonts={fonts:?}; ref Aptos w0={:.2}, y_span={:.2}",
                v[0], v[1], ref_v[0], ref_v[1]
            ));
        }
    }

    // Aptos Display + altName="Arial": must not resolve to Arial, must keep Aptos Display vertical pitch (`146.52 pt`),
    // and must shift away from Arial width (`346.62 pt`) to `< 340.0 pt` (`Aptos Display` is a cloud font without a
    // fallback advance table — `d-400-aptos-widths` covers `Aptos` 4 faces only; Commander approved 2026-12-21).
    let disp = "wa02-aptos-display-altname-arial";
    let v = &values[disp];
    let r = &truth[disp];
    let want_ys: f32 = r["y_span_pt"].parse().unwrap();
    let fonts = &docs[disp].base_fonts;
    if font_matches_any(fonts, ARIAL_NAMES) || v[0] >= 340.0 || (v[1] - want_ys).abs() > 1.0 {
        wrong.push(format!(
            "{disp}: got w0={:.2}, y_span={:.2}, fonts={fonts:?}; expected !Arial, w0<340.0, y_span={want_ys:.2}",
            v[0], v[1]
        ));
    }

    assert!(wrong.is_empty(), "W3-A mismatches:\n{}", wrong.join("\n"));
}

/// TW3A2 (RA2, RA3 — non-regression guards): a genuinely missing non-Office font with `altName="Times New Roman"`
/// still resolves to `Times New Roman`, and installed `Calibri` with `altName="Courier New"` stays `Calibri`.
#[test]
fn tw3a2_missing_non_office_altname_and_installed_font_guards() {
    let docs = exported("a");
    let values = line_span_values("a");
    let truth = by_doc(table("a", "word.tsv"));

    let tnr = "wa05-missing-font-altname-tnr-guard";
    assert!(
        font_matches_any(&docs[tnr].base_fonts, TNR_NAMES),
        "{tnr}: missing non-Office font must still use altName Times New Roman, got {:?}",
        docs[tnr].base_fonts
    );
    let want_tnr_w: f32 = truth[tnr]["w0_pt"].parse().unwrap();
    assert!(
        (values[tnr][0] - want_tnr_w).abs() <= 5.0,
        "{tnr}: w0={:.2} vs Word {want_tnr_w:.2}",
        values[tnr][0]
    );

    let cal = "wa06-installed-calibri-altname-courier-guard";
    assert!(
        !font_matches(&docs[cal].base_fonts, "CourierNew"),
        "{cal}: installed Calibri must not redirect to altName Courier New, got {:?}",
        docs[cal].base_fonts
    );
    let want_cal_w: f32 = truth[cal]["w0_pt"].parse().unwrap();
    assert!(
        (values[cal][0] - want_cal_w).abs() <= 5.0,
        "{cal}: w0={:.2} vs Word {want_cal_w:.2}",
        values[cal][0]
    );
}

/// TW3A3 (RA2, RA3 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw3a3_untouched_a_cases_keep_baseline_golden() {
    let values = line_span_values("a");
    same_as_today(
        "a",
        &values,
        &[
            "wa04-ref-aptos-no-altname",
            "wa05-missing-font-altname-tnr-guard",
            "wa06-installed-calibri-altname-courier-guard",
        ],
    );
}

// --- W3-B: <w:name w:val="Normal"/> without w:default="1" ---

/// `[x0_pt, y_span_pt, line_count]` for each W3-B document.
fn b_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("b");
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let x0 = info.lines.first().map(|l| l.x0).unwrap_or(0.0);
        let y_span = if info.lines.len() >= 2 {
            info.lines.last().unwrap().y1 - info.lines.first().unwrap().y1
        } else {
            0.0
        };
        out.insert(name.clone(), vec![x0, y_span, info.lines.len() as f32]);
    }
    out
}

fn check_b_against_word(doc_ids: &[&str]) {
    let docs = exported("b");
    let values = b_values();
    let truth = by_doc(table("b", "word.tsv"));
    let mut wrong = Vec::new();
    for &doc in doc_ids {
        let v = &values[doc];
        let r = &truth[doc];
        let want_x0: f32 = r["x0_pt"].parse().unwrap();
        let want_ys: f32 = r["y_span_pt"].parse().unwrap();
        let want_font = &r["font"];
        let font_tokens = if want_font.contains("Arial") { ARIAL_NAMES } else { TNR_NAMES };
        let ok = (v[0] - want_x0).abs() <= 1.5
            && (v[1] - want_ys).abs() <= 4.0
            && font_matches_any(&docs[doc].base_fonts, font_tokens);
        if !ok {
            wrong.push(format!(
                "{doc}: got x0={:.2}, y_span={:.2}, fonts={:?}; Word 365 x0={want_x0:.2}, y_span={want_ys:.2}, font={want_font}",
                v[0], v[1], docs[doc].base_fonts
            ));
        }
    }
    assert!(wrong.is_empty(), "W3-B mismatches:\n{}", wrong.join("\n"));
}

/// TW3B1 (RB1, RB2): `<w:name w:val="Normal"/>` without `w:default="1"` (`styleId="Normal"` or `styleId="a"`,
/// `compatMode` 14 and 15) acts as the default paragraph style (`x0=108pt`, `Arial 14pt`, `y_span=122pt`).
#[test]
fn tw3b1_normal_name_without_default_attr_applies_as_default_style() {
    check_b_against_word(&[
        "wb01-normal-no-default-id-normal-m15",
        "wb02-normal-no-default-id-a-m15",
        "wb03-normal-no-default-m14",
    ]);
}

/// TW3B2 (RB3, RB4, RB5 — non-regression guards): explicit `w:default="1"` on another style wins over
/// non-default `Normal`, standard `Normal` with `w:default="1"` works, and no-Normal/no-default falls back to `docDefaults`.
#[test]
fn tw3b2_explicit_default_and_no_normal_guards() {
    check_b_against_word(&[
        "wb04-explicit-default-wins-guard",
        "wb05-standard-normal-default-guard",
        "wb06-no-default-no-normal-guard",
    ]);
}

/// TW3B3 (RB3–RB5 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw3b3_untouched_b_cases_keep_baseline_golden() {
    let values = b_values();
    same_as_today(
        "b",
        &values,
        &[
            "wb04-explicit-default-wins-guard",
            "wb05-standard-normal-default-guard",
            "wb06-no-default-no-normal-guard",
        ],
    );
}

// --- W3-C: word_missing_stand_ins (Big5 0x88 + Arabic/Hebrew 0xB2/0xB1/csb0 + Myriad Pro guard) ---

/// TW3C1 (RC1, RC2): Big5 `w:charset="88"` maps `family="roman"` to `PMingLiU` and other families to `Microsoft JhengHei`.
#[cfg(windows)]
#[test]
fn tw3c1_big5_charset88_maps_to_pmingliu_and_jhenghei() {
    let docs = exported("c");
    let values = line_span_values("c");
    let truth = by_doc(table("c", "word.tsv"));
    let mut wrong = Vec::new();

    // `PMingLiU` is an Office cloud font not pre-installed in `C:\Windows\Fonts` on Japanese Windows; when absent,
    // `WORD_PMINGLIU_STAND_INS` falls back to serif CJK `SimSun` (`1.00 em`, matching PMingLiU's `62.40 pt` pitch
    // to 0.00 pt) instead of sans-serif `Microsoft JhengHei` (Commander approved 2026-12-21; PMingLiU priority is
    // pinned in `shape_view::font_resolution_tests::word_decides_a_missing_typeface_by_its_font_table_entry`).
    const BIG5_SERIF_NAMES: &[&str] = &["PMingLiU", "MingLiU", "SimSun", "MS-Mincho"];
    for (doc, want_serif) in [
        ("wc01-big5-roman-pmingliu", true),
        ("wc02-big5-swiss-jhenghei", false),
    ] {
        let fonts = &docs[doc].base_fonts;
        let ys = values[doc][1];
        let want_ys: f32 = truth[doc]["y_span_pt"].parse().unwrap();
        let font_ok = if want_serif {
            font_matches_any(fonts, BIG5_SERIF_NAMES) && !font_matches(fonts, "JhengHei")
        } else {
            font_matches(fonts, "JhengHei")
        };
        if !font_ok || (ys - want_ys).abs() > 8.0 {
            wrong.push(format!(
                "{doc}: got fonts={fonts:?}, y_span={ys:.2}; expected {}, Word 365 y_span={want_ys:.2}",
                if want_serif { "PMingLiU/SimSun (not JhengHei)" } else { "JhengHei" }
            ));
        }
    }
    assert!(wrong.is_empty(), "W3-C Big5 mismatches:\n{}", wrong.join("\n"));
}

/// TW3C2 (RC3, RC4): Arabic (`charset="B2"` or `csb0` bit 6 = `IranNastaliq` `2ece4b6c84`) and Hebrew
/// (`charset="B1"` or `csb0` bit 5) missing fonts fall back to `Times New Roman`, NOT `Cambria`/`Segoe UI`.
#[test]
fn tw3c2_arabic_and_hebrew_missing_fonts_map_to_times_new_roman() {
    let docs = exported("c");
    let mut wrong = Vec::new();

    for doc in [
        "wc03-arabic-charset-b2-tnr",
        "wc04-arabic-csb0-bit6-irannastaliq-tnr",
        "wc05-hebrew-charset-b1-tnr",
        "wc06-hebrew-csb0-bit5-tnr",
    ] {
        let fonts = &docs[doc].base_fonts;
        let has_tnr = font_matches_any(fonts, TNR_NAMES);
        let fell_to_segoe = font_matches(fonts, "SegoeUI");
        if !has_tnr || fell_to_segoe {
            wrong.push(format!(
                "{doc}: got fonts={fonts:?}; expected Times New Roman (and NOT Segoe UI)"
            ));
        }
    }
    assert!(wrong.is_empty(), "W3-C Arabic/Hebrew mismatches:\n{}", wrong.join("\n"));
}

/// TW3C3 (RC5, RC6 — non-regression guards): `Myriad Pro` + `altName="Segoe UI"` (`214f17788e`) MUST keep
/// `Segoe UI` (matching Windows Word 365), and plain Western `roman` (`charset="00"`) MUST keep `Cambria`.
#[cfg(windows)]
#[test]
fn tw3c3_myriad_segoe_ui_and_western_cambria_guards() {
    let docs = exported("c");
    let values = line_span_values("c");
    let truth = by_doc(table("c", "word.tsv"));

    let myr = "wc07-myriad-altname-segoeui-guard";
    assert!(
        font_matches(&docs[myr].base_fonts, "SegoeUI"),
        "{myr}: altName=\"Segoe UI\" must stay Segoe UI on Windows (214f17788e), got {:?}",
        docs[myr].base_fonts
    );
    let want_myr_ys: f32 = truth[myr]["y_span_pt"].parse().unwrap();
    assert!(
        (values[myr][1] - want_myr_ys).abs() <= 4.0,
        "{myr}: y_span={:.2} vs Word {want_myr_ys:.2}",
        values[myr][1]
    );

    let wes = "wc08-western-roman-cambria-guard";
    assert!(
        font_matches(&docs[wes].base_fonts, "Cambria"),
        "{wes}: Western missing roman font must stay Cambria, got {:?}",
        docs[wes].base_fonts
    );
    let want_wes_ys: f32 = truth[wes]["y_span_pt"].parse().unwrap();
    assert!(
        (values[wes][1] - want_wes_ys).abs() <= 4.0,
        "{wes}: y_span={:.2} vs Word {want_wes_ys:.2}",
        values[wes][1]
    );
}

/// TW3C4 (RC5, RC6 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw3c4_untouched_c_cases_keep_baseline_golden() {
    let values = line_span_values("c");
    same_as_today(
        "c",
        &values,
        &[
            "wc07-myriad-altname-segoeui-guard",
            "wc08-western-roman-cambria-guard",
        ],
    );
}

// --- W3-D: Part A adjacent </w:tbl><w:tbl> merge & Part B <w:tblPrChange><w:tblLayout w:type="fixed"/> ---

fn row_total_width(vsegs: &[(f32, f32, f32)], mid_y: Option<f32>) -> f32 {
    let xs: Vec<f32> = match mid_y {
        Some(my) => vsegs.iter().filter(|&&(y0, y1, _)| y0 - 1.0 <= my && my <= y1 + 1.0).map(|&(_, _, x)| x).collect(),
        None => vsegs.iter().map(|&(_, _, x)| x).collect(),
    };
    let u = dedup_sorted(xs, 0.5);
    if u.len() >= 2 { u[u.len() - 1] - u[0] } else { 0.0 }
}

/// `[t1_total_pt, t2_total_pt, dy_pt, hlines_count]` for each W3-D document.
fn d_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("d");
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let t1_mid = info.lines.iter().find(|l| l.text().contains("T1_C1")).map(Line::mid_y);
        let t2_mid = info.lines.iter().find(|l| l.text().contains("T2_C1")).map(Line::mid_y);
        let (tot1, tot2, dy) = if t1_mid.is_some() || t2_mid.is_some() {
            let t1 = t1_mid.map_or(0.0, |m| row_total_width(&info.vsegs, Some(m)));
            let t2 = t2_mid.map_or(0.0, |m| row_total_width(&info.vsegs, Some(m)));
            let dy = match (t1_mid, t2_mid) {
                (Some(a), Some(b)) => b - a,
                _ => 0.0,
            };
            (t1, t2, dy)
        } else {
            (row_total_width(&info.vsegs, None), 0.0, 0.0)
        };
        out.insert(name.clone(), vec![tot1, tot2, dy, info.hlines_y.len() as f32]);
    }
    out
}

/// TW3D1 (RD1): adjacent inline `</w:tbl><w:tbl>` (direct, bookmark, commentRange, differing borders/look,
/// and deleted `T2` rows under `--print-markup`) merge so `T2` inherits `T1`'s scale (`~230 pt`, not `400 pt`)
/// with 0 pt vertical gap (`dy ~ 13.2 pt`). Also `T1` auto + `T2` fixed merges with 0 pt gap (`dy ~ 13.7 pt`).
#[test]
fn tw3d1_adjacent_tables_merge_and_inherit_width_scale() {
    let values = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();

    for doc in [
        "wd01-adj-plain-merge",
        "wd02-adj-bookmark-merge",
        "wd03-adj-comment-range-merge",
        "wd04-adj-diff-bdr-look-merge",
        "wd06-adj-t2-del-rows-merge",
    ] {
        let v = &values[doc];
        let want_t2: f32 = truth[doc]["t2_total_pt"].parse().unwrap();
        let want_dy: f32 = truth[doc]["dy_pt"].parse().unwrap();
        // Merged T2 width is ~225–230 pt (far below unmerged 400 pt), and dy is 1 row (~13.2 pt, no blank line).
        if (v[1] - want_t2).abs() > 10.0 || (v[2] - want_dy).abs() > 3.0 {
            wrong.push(format!(
                "{doc}: got T2={:.2} pt, dy={:.2} pt, hlines={}; Word 365 T2={want_t2:.2} pt, dy={want_dy:.2} pt",
                v[1], v[2], v[3]
            ));
        }
    }

    // wd05 (T1 auto + T2 fixed 400pt): merged with 0 pt gap (dy ~ 13.7 pt, vs separated <w:p/> 26.3 pt),
    // keeping T1 full width (~720 pt) and T2 at 400 pt.
    let d5 = "wd05-adj-t1-auto-t2-fixed-merge";
    let v5 = &values[d5];
    let want_t1_5: f32 = truth[d5]["t1_total_pt"].parse().unwrap();
    let want_t2_5: f32 = truth[d5]["t2_total_pt"].parse().unwrap();
    let want_dy_5: f32 = truth[d5]["dy_pt"].parse().unwrap();
    if (v5[0] - want_t1_5).abs() > 5.0 || (v5[1] - want_t2_5).abs() > 5.0 || (v5[2] - want_dy_5).abs() > 3.0 {
        wrong.push(format!(
            "{d5}: got T1={:.2} pt, T2={:.2} pt, dy={:.2} pt; Word 365 T1={want_t1_5:.2} pt, T2={want_t2_5:.2} pt, dy={want_dy_5:.2} pt",
            v5[0], v5[1], v5[2]
        ));
    }

    assert!(wrong.is_empty(), "W3-D Part A merge mismatches:\n{}", wrong.join("\n"));
}

/// TW3D2 (RD2 — non-merge guards): `<w:p/>`, deleted `<w:p>`, floating `T1`, and floating `T2` MUST NOT merge
/// (`T2` keeps its full `400.0 pt` width).
#[test]
fn tw3d2_separated_and_floating_tables_do_not_merge_guards() {
    let values = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in [
        "wd07-sep-p-nomerge-guard",
        "wd08-sep-del-p-nomerge-guard",
        "wd09-t1-float-nomerge-guard",
        "wd10-t2-float-nomerge-guard",
    ] {
        let v = &values[doc];
        let want_t2: f32 = truth[doc]["t2_total_pt"].parse().unwrap();
        if (v[1] - want_t2).abs() > 3.0 {
            wrong.push(format!("{doc}: got T2={:.2} pt (expected unmerged {want_t2:.2} pt)", v[1]));
        }
    }
    assert!(wrong.is_empty(), "W3-D Part A non-merge guard failures:\n{}", wrong.join("\n"));
}

/// TW3D3 (RD3): `<w:tblPrChange><w:tblPr><w:tblLayout w:type="fixed"/>` WITH at least one `<w:tcPrChange>`
/// or `<w:trPrChange>` in the table enforces fixed layout (`505.87 pt`, NOT autofit `678.10 pt`).
#[test]
fn tw3d3_tblprchange_fixed_with_tcpr_or_trpr_change_enforces_fixed_layout() {
    let values = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in [
        "wd11-tblprchange-fixed-with-tcprchange",
        "wd12-tblprchange-fixed-with-trprchange",
    ] {
        let v = &values[doc];
        let want_t1: f32 = truth[doc]["t1_total_pt"].parse().unwrap();
        if (v[0] - want_t1).abs() > 3.0 {
            wrong.push(format!(
                "{doc}: got T1={:.2} pt; Word 365 fixed={want_t1:.2} pt (autofit overflow would be ~678 pt)",
                v[0]
            ));
        }
    }
    assert!(wrong.is_empty(), "W3-D Part B mismatches:\n{}", wrong.join("\n"));
}

/// TW3D4 (RD4 — non-regression guard): lone `<w:tblPrChange><w:tblLayout w:type="fixed"/>` WITHOUT any
/// `<w:tcPrChange>`/`<w:trPrChange>`, or empty `<w:tblPrChange>` WITH `<w:tcPrChange>`, stays autofit (`~678 pt`).
#[test]
fn tw3d4_lone_or_empty_tblprchange_stays_autofit_guard() {
    let values = d_values();
    let truth = by_doc(table("d", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in [
        "wd13-lone-tblprchange-fixed-guard",
        "wd14-empty-tblprchange-with-tcprchange-guard",
    ] {
        let v = &values[doc];
        let want_t1: f32 = truth[doc]["t1_total_pt"].parse().unwrap();
        // Must stay autofit-expanded (well above fixed 505.87 pt, matching Word ~678 pt within 15 pt for font metrics).
        if (v[0] - want_t1).abs() > 15.0 || v[0] < 550.0 {
            wrong.push(format!(
                "{doc}: got T1={:.2} pt; expected autofit ~{want_t1:.2} pt (must NOT snap to fixed 505.87 pt)",
                v[0]
            ));
        }
    }
    assert!(wrong.is_empty(), "W3-D Part B guard failures:\n{}", wrong.join("\n"));
}

/// TW3D5 (RD2, RD4 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw3d5_untouched_d_cases_keep_baseline_golden() {
    let values = d_values();
    same_as_today(
        "d",
        &values,
        &[
            "wd07-sep-p-nomerge-guard",
            "wd08-sep-del-p-nomerge-guard",
            "wd09-t1-float-nomerge-guard",
            "wd10-t2-float-nomerge-guard",
            "wd13-lone-tblprchange-fixed-guard",
            "wd14-empty-tblprchange-with-tcprchange-guard",
        ],
    );
}

/// Fixture completeness guard: ensures every Wave 3 fixture listed in `cases.tsv` and `word.tsv` exists.
#[test]
fn the_fixtures_cover_the_design() {
    for (part, expected) in [("a", 6usize), ("b", 6), ("c", 8), ("d", 14)] {
        let cases = table(part, "cases.tsv");
        let word = table(part, "word.tsv");
        assert_eq!(cases.len(), expected, "{part}/cases.tsv count");
        assert_eq!(word.len(), expected, "{part}/word.tsv count");
        for r in &cases {
            let p = part_dir(part).join(format!("{}.docx", r["doc"]));
            assert!(p.exists(), "missing fixture {}", p.display());
        }
    }
}

/// Writes this OS's baseline goldens (`golden.<os>.tsv`) for all four Wave 3 parts.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_golden("a", &line_span_values("a"));
    write_golden("b", &b_values());
    write_golden("c", &line_span_values("c"));
    write_golden("d", &d_values());
}
