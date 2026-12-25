// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #400 (K0192), Windows and common Wave 5:
//! - W5-A (Tabs):
//!   - W5-A1: `compat < 15` explicit tab stop past body width unwraps the rest of the line
//!            (vs default-tab wrap and `compat >= 15` Left wrap guards).
//!   - W5-A2: `compat >= 15` `TabAlign::Right` past column width clamps to column right margin
//!            (vs `compat < 15` unclamped and `b6` past-right-indent-inside-column guards).
//!   - W5-A3: underline / strike / highlight on `<w:tab/>` runs draw across `[from, target]`
//!            (vs plain / `w:u="none"` tab guard).
//! - W5-B (Shapes):
//!   - W5-B1: multiple `<wp:wrapTopAndBottom/>` shapes in one paragraph interleave in ascending
//!            `offset_y` order (vs single `behindDoc=0/1` and `wrapSquare behindDoc=1` guards).
//!   - W5-B2: `<a:custGeom>` single-axis `<a:path>` (`w=0` or `h=0`) independent axis scaling in
//!            `FormulaGeometry::outline` (plus PDF rendering guards).
//! - W5-C (`<w:pBdr><w:between>`):
//!   - W5-C1: `between`-only consecutive paragraphs draw borders (vs isolated / separated guards).
//!   - W5-C2: vertical position `y_between = A_line_bottom + A.space_after + b.space`.
//!   - W5-C3: upper paragraph `A` owns `<w:between>` across consecutive border groups (vs 4-side white guard).
//! - W5-E (Tracked changes on list items):
//!   - W5-E1: `p.mark_revision` decorates `LABEL` + `Unit::ListTab` in All Markup (vs run-only `ins`/`del` guards).
//!   - W5-E2: Original/Final dual counters + All Markup dual numbering (vs plain-para `pPr/rPr/del` guard).
//!
//! Design: `tasks/doc/test-design/issue-400-win-wave5.md`.
//! Fixtures: `test/fixtures/issue400-win-wave5/{a,b,c,e,e-format}/` (`scripts/gen-issue400-win-wave5-fixtures.py`).
//! Truth values: `word.tsv` measured with real Windows Word 365 COM.
//! Baseline goldens: `golden.<os>.tsv`, written via:
//! `IBIS_400_WRITE_GOLDEN=1 python scripts/cargo-shim/cargo test --release -p ibis-office-app --test issue400_win_wave5 -- --ignored write_this_os_golden`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use ibis_doc_model::shape_geometry::{FormulaGeometry, GeometryDef, GeometryPath, PathFill, PathOp};
use ibis_pdf::scene::DisplayCmd;
use ibis_pdf::{CharBox, PdfContainer, interpret};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn part_dir(part: &str) -> PathBuf {
    root().join("test/fixtures/issue400-win-wave5").join(part)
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
    y0: f32,
    y1: f32,
    chars: Vec<CharBox>,
}

impl Line {
    fn text(&self) -> String {
        self.chars.iter().map(|c| c.ch).collect()
    }
}

#[derive(Clone, Debug)]
struct DrawItem {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    rgba: [u8; 4],
}

impl DrawItem {
    fn width(&self) -> f32 {
        (self.x1 - self.x0).abs()
    }
    fn height(&self) -> f32 {
        (self.y1 - self.y0).abs()
    }
    fn mid_y(&self) -> f32 {
        (self.y0 + self.y1) * 0.5
    }
}

#[derive(Clone, Debug)]
struct GlyphRun {
    x: f32,
    y: f32,
    rgba: [u8; 4],
}

struct PdfDocInfo {
    lines: Vec<Line>,
    draws: Vec<DrawItem>,
    runs: Vec<GlyphRun>,
}

fn is_black(rgba: [u8; 4]) -> bool {
    rgba[0] < 35 && rgba[1] < 35 && rgba[2] < 35
}

fn is_white(rgba: [u8; 4]) -> bool {
    rgba[0] > 240 && rgba[1] > 240 && rgba[2] > 240
}

fn is_purple(rgba: [u8; 4]) -> bool {
    rgba[0] > 70 && rgba[2] > 80 && rgba[0] > rgba[1].saturating_add(30) && rgba[2] > rgba[1].saturating_add(35)
}

fn is_green(rgba: [u8; 4]) -> bool {
    rgba[1] > 85 && rgba[1] > rgba[0].saturating_add(35) && rgba[1] > rgba[2].saturating_add(20)
}

fn is_blue(rgba: [u8; 4]) -> bool {
    rgba[2] > 120 && rgba[2] > rgba[0].saturating_add(60)
}

fn is_red(rgba: [u8; 4]) -> bool {
    rgba[0] > 140 && rgba[0] > rgba[1].saturating_add(60) && rgba[0] > rgba[2].saturating_add(60)
}

fn is_yellow(rgba: [u8; 4]) -> bool {
    rgba[0] > 200 && rgba[1] > 200 && rgba[2] < 80
}

fn read_pdf_info(pdf: Vec<u8>) -> PdfDocInfo {
    let mut container = PdfContainer::from_bytes(pdf).expect("PDF opens");
    let page_infos = ibis_pdf::scene::collect_pages(&mut container).expect("PDF pages");
    let page_w = page_infos[0].media_box.width().abs();
    let page_h = page_infos[0].media_box.height().abs();
    let scene = interpret::interpret_page_scene(&mut container, 0).expect("interpret page 0");

    let mut lines: Vec<Line> = Vec::new();
    for c in scene.text_index.chars.into_iter().filter(|c| !c.ch.is_whitespace()) {
        match lines.iter_mut().find(|l| (l.y1 - c.rect_pt.y1).abs() < 2.0) {
            Some(l) => {
                l.x0 = l.x0.min(c.rect_pt.x0);
                l.y0 = l.y0.min(c.rect_pt.y0);
                l.chars.push(c);
            }
            None => lines.push(Line {
                x0: c.rect_pt.x0,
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

    let mut draws = Vec::new();
    let mut runs = Vec::new();
    for cmd in &scene.display_list {
        match cmd {
            DisplayCmd::DrawRect { rect, fill_rgba: Some(rgba) } => {
                let (x0, x1) = (rect.x0.min(rect.x1), rect.x0.max(rect.x1));
                let (y0, y1) = (rect.y0.min(rect.y1), rect.y0.max(rect.y1));
                // Skip full-page white background fill.
                if is_white(*rgba) && (x1 - x0) > page_w - 5.0 && (y1 - y0) > page_h - 5.0 {
                    continue;
                }
                draws.push(DrawItem { x0, y0, x1, y1, rgba: *rgba });
            }
            DisplayCmd::DrawPath { bounds, fill_rgba, stroke_rgba, .. } => {
                if let Some(rgba) = stroke_rgba.or(*fill_rgba) {
                    let (x0, x1) = (bounds.x0.min(bounds.x1), bounds.x0.max(bounds.x1));
                    let (y0, y1) = (bounds.y0.min(bounds.y1), bounds.y0.max(bounds.y1));
                    if is_white(rgba) && (x1 - x0) > page_w - 5.0 && (y1 - y0) > page_h - 5.0 {
                        continue;
                    }
                    draws.push(DrawItem { x0, y0, x1, y1, rgba });
                }
            }
            DisplayCmd::DrawGlyphRun { text, origin, rgba, .. }
            | DisplayCmd::DrawStyledGlyphRun { text, origin, rgba, .. } => {
                if !text.trim().is_empty() {
                    runs.push(GlyphRun {
                        x: origin.0,
                        y: origin.1,
                        rgba: *rgba,
                    });
                }
            }
            _ => {}
        }
    }
    draws.sort_by(|a, b| a.y0.total_cmp(&b.y0).then_with(|| a.x0.total_cmp(&b.x0)));
    PdfDocInfo { lines, draws, runs }
}

fn exported_with(part: &'static str, print_markup: bool) -> &'static BTreeMap<String, PdfDocInfo> {
    static PARTS: std::sync::OnceLock<std::sync::Mutex<BTreeMap<(&'static str, bool), &'static BTreeMap<String, PdfDocInfo>>>> =
        std::sync::OnceLock::new();
    let mut parts = PARTS.get_or_init(Default::default).lock().unwrap();
    if let Some(done) = parts.get(&(part, print_markup)) {
        return done;
    }
    let tag = if print_markup { format!("{part}-markup") } else { part.to_string() };
    let dir = root().join("target/issue400-win-wave5").join(&tag);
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
        out.insert(stem, read_pdf_info(pdf_bytes));
    }
    let leaked: &'static BTreeMap<String, PdfDocInfo> = Box::leak(Box::new(out));
    parts.insert((part, print_markup), leaked);
    leaked
}

fn exported(part: &'static str) -> &'static BTreeMap<String, PdfDocInfo> {
    exported_with(part, false)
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

// --- W5-A: Tabs (W5-A1 / W5-A2 / W5-A3) ---

fn marker_x0(info: &PdfDocInfo) -> f32 {
    for l in &info.lines {
        let t = l.text();
        if t.contains("TOP_LINE") || t.contains("BOT_LINE") {
            continue;
        }
        // Check for standalone 'X' or 'WORD' or dot leader.
        if let Some(c) = l.chars.iter().find(|c| c.ch == 'X') {
            return c.rect_pt.x0;
        }
        if t.contains("WORD") {
            if let Some(pos) = t.find("WORD") {
                return l.chars[pos].rect_pt.x0;
            }
        }
        if t.contains("...") {
            return l.chars.first().map_or(0.0, |c| c.rect_pt.x0);
        }
    }
    0.0
}

fn dot_leader_span(info: &PdfDocInfo) -> f32 {
    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    for l in &info.lines {
        for c in &l.chars {
            if c.ch == '.' {
                min_x = min_x.min(c.rect_pt.x0);
                max_x = max_x.max(c.rect_pt.x1);
            }
        }
    }
    // ibisOffice emits dot leaders as small filled rectangles (`Item::Rect`) between TOP_LINE and BOT_LINE.
    let band_y0 = info.lines.iter().find(|l| l.text().contains("TOP_LINE")).map_or(0.0, |l| l.y1);
    let band_y1 = info.lines.iter().find(|l| l.text().contains("BOT_LINE")).map_or(f32::INFINITY, |l| l.y0);
    for d in &info.draws {
        if d.y0 >= band_y0 - 2.0
            && d.y1 <= band_y1 + 2.0
            && d.width() > 0.2
            && d.width() < 3.0
            && d.height() > 0.2
            && d.height() < 3.0
        {
            min_x = min_x.min(d.x0);
            max_x = max_x.max(d.x1);
        }
    }
    if min_x.is_finite() { (max_x - min_x).max(0.0) } else { 0.0 }
}

/// `[dy_pt, marker_x0, decor_count, decor_max_w]` for each W5-A document.
fn a_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("a");
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let top = info.lines.iter().find(|l| l.text().contains("TOP_LINE"));
        let bot = info.lines.iter().find(|l| l.text().contains("BOT_LINE"));
        let dy = match (top, bot) {
            (Some(t), Some(b)) => b.y0 - t.y0,
            _ => 0.0,
        };
        let mx = marker_x0(info);
        let decors: Vec<&DrawItem> = info
            .draws
            .iter()
            .filter(|d| (d.width() > 15.0 && d.height() < 3.0) || (d.width() > 15.0 && d.height() >= 6.0 && is_yellow(d.rgba)))
            .collect();
        let max_w = decors.iter().map(|d| d.width()).fold(0.0f32, f32::max);
        out.insert(name.clone(), vec![dy, mx, decors.len() as f32, max_w]);
    }
    out
}

/// TW5A1 (RA1): `compat < 15` explicit tab stop past body width (`pos=9270 > 432pt`) unwraps the rest of the line
/// (`dy ≈ 41.4 pt`, `X` placed past margin, dot leader spans `~470 pt`).
#[test]
fn tw5a1_compat_lt15_explicit_tab_past_width_unwraps_line() {
    let docs = exported("a");
    let values = a_values();
    let truth = by_doc(table("a", "word.tsv"));
    let mut wrong = Vec::new();

    for doc in [
        "wa01-c14-left-past-width-3tabs",
        "wa02-c12-left-past-width-3tabs",
        "wa03-c14-left-past-width-text-x",
        "wa04-c14-center-past-width-text-x",
        "wa05-c14-leader-dot-past-width",
    ] {
        let v = &values[doc];
        let want_dy: f32 = truth[doc]["dy_pt"].parse().unwrap();
        let want_mx: f32 = truth[doc]["marker_x0"].parse().unwrap();
        if (v[0] - want_dy).abs() > 2.5 {
            wrong.push(format!("{doc}: dy={:.2} pt (Word 365 {want_dy:.2} pt)", v[0]));
        }
        if want_mx > 100.0 && (v[1] - want_mx).abs() > 4.0 {
            wrong.push(format!("{doc}: marker_x0={:.2} pt (Word 365 {want_mx:.2} pt)", v[1]));
        }
    }
    let dots = dot_leader_span(&docs["wa05-c14-leader-dot-past-width"]);
    if dots < 400.0 {
        wrong.push(format!("wa05-c14-leader-dot-past-width: dot leader span={dots:.2} pt (expected >= 400 pt)"));
    }
    assert!(wrong.is_empty(), "W5-A1 mismatches:\n{}", wrong.join("\n"));
}

/// TW5A2 (RA2): `compat >= 15` `TabAlign::Right` past column width clamps to column right edge (`X` at `~513.5 pt`, NOT `544.8 pt`).
#[test]
fn tw5a2_compat_ge15_right_tab_past_column_clamps_to_margin() {
    let values = a_values();
    let truth = by_doc(table("a", "word.tsv"));
    let doc = "wa09-c15-right-past-col-clamps";
    let v = &values[doc];
    let want_dy: f32 = truth[doc]["dy_pt"].parse().unwrap();
    let want_mx: f32 = truth[doc]["marker_x0"].parse().unwrap();
    assert!(
        (v[0] - want_dy).abs() <= 2.5 && (v[1] - want_mx).abs() <= 4.0,
        "{doc}: got dy={:.2}, X.x0={:.2}; Word 365 dy={want_dy:.2}, X.x0={want_mx:.2}",
        v[0], v[1]
    );
}

/// TW5A3 (RA3): Underlined, struck-through, and highlighted `<w:tab/>` runs draw across `[from, target]`.
#[test]
fn tw5a3_tab_run_underline_strike_and_highlight_draw_across_span() {
    let docs = exported("a");
    let mut wrong = Vec::new();

    // wa12: P1 standalone underlined tab (w ~188pt), P2 "Text"+underlined tab (w ~216pt).
    let d12 = &docs["wa12-tab-underline"].draws;
    let p1_u = d12.iter().filter(|d| d.y0 < 88.0 && d.height() < 3.0).map(DrawItem::width).fold(0.0f32, f32::max);
    let p2_u = d12.iter().filter(|d| d.y0 >= 88.0 && d.height() < 3.0).map(DrawItem::width).fold(0.0f32, f32::max);
    if p1_u < 150.0 || p2_u < 190.0 {
        wrong.push(format!("wa12-tab-underline: p1_u_w={p1_u:.2} (want ~188), p2_u_w={p2_u:.2} (want ~216)"));
    }

    // wa13: P1 struck-through tab (w ~187pt), P2 yellow highlight rect across tab (w ~189pt, h >= 8pt).
    let d13 = &docs["wa13-tab-strike-and-highlight"].draws;
    let strike_w = d13.iter().filter(|d| d.height() < 3.0).map(DrawItem::width).fold(0.0f32, f32::max);
    let hl_w = d13.iter().filter(|d| d.height() >= 8.0 && is_yellow(d.rgba)).map(DrawItem::width).fold(0.0f32, f32::max);
    if strike_w < 150.0 || hl_w < 150.0 {
        wrong.push(format!("wa13-tab-strike-and-highlight: strike_w={strike_w:.2} (want ~187), yellow_hl_w={hl_w:.2} (want ~189)"));
    }

    assert!(wrong.is_empty(), "W5-A3 mismatches:\n{}", wrong.join("\n"));
}

/// TW5A4 (RA4–RA8 — non-regression guards): `compat=15` Left wraps, default tabs wrap (H5-5), E-D4 wraps,
/// `compat=14` Right stays unclamped, `compat=15` Right past right-indent inside column (`b6`) stays unclamped,
/// and plain / `w:u="none"` tabs draw 0 decorations.
#[test]
fn tw5a4_tab_guards_wrap_noclamp_b6_and_plain_tab() {
    let values = a_values();
    let truth = by_doc(table("a", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in [
        "wa06-c15-left-past-width-guard",
        "wa07-c14-default-tabs-wrap-guard",
        "wa08-c15-ed4-text-tab-word-guard",
        "wa10-c14-right-past-col-noclamp-guard",
        "wa11-c15-right-past-indent-in-col-guard",
    ] {
        let v = &values[doc];
        let want_dy: f32 = truth[doc]["dy_pt"].parse().unwrap();
        let want_mx: f32 = truth[doc]["marker_x0"].parse().unwrap();
        if (v[0] - want_dy).abs() > 2.5 {
            wrong.push(format!("{doc}: dy={:.2} vs Word {want_dy:.2}", v[0]));
        }
        if want_mx > 1.0 && (v[1] - want_mx).abs() > 4.0 {
            wrong.push(format!("{doc}: marker_x0={:.2} vs Word {want_mx:.2}", v[1]));
        }
    }
    let plain = &values["wa14-tab-plain-no-decor-guard"];
    if plain[2] > 0.0 {
        wrong.push(format!("wa14-tab-plain-no-decor-guard: expected 0 decorations, got {}", plain[2]));
    }
    assert!(wrong.is_empty(), "W5-A guard failures:\n{}", wrong.join("\n"));
}

/// TW5A5 (RA4–RA8 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw5a5_untouched_a_cases_keep_baseline_golden() {
    let values = a_values();
    same_as_today(
        "a",
        &values,
        &[
            "wa06-c15-left-past-width-guard",
            "wa07-c14-default-tabs-wrap-guard",
            "wa08-c15-ed4-text-tab-word-guard",
            "wa10-c14-right-past-col-noclamp-guard",
            "wa11-c15-right-past-indent-in-col-guard",
            "wa14-tab-plain-no-decor-guard",
        ],
    );
}

// --- W5-B: Multiple wrapTopAndBottom & custGeom single-axis path ---

fn dedup_shape_ys(draws: &[DrawItem]) -> Vec<f32> {
    let mut ys: Vec<f32> = draws
        .iter()
        .filter(|d| d.width() > 50.0 || d.height() > 20.0)
        .map(|d| d.y0)
        .collect();
    ys.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<f32> = Vec::new();
    for y in ys {
        if out.last().is_none_or(|&prev| y - prev > 1.0) {
            out.push(y);
        }
    }
    out
}

/// `[l0_x0, l0_y0, l1_y0, l2_y0, l3_y0, shape0_y0, shape_last_y0, unique_shape_y_count]` for W5-B.
fn b_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("b");
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let l0_x0 = info.lines.first().map_or(0.0, |l| l.x0);
        let ly = |i: usize| info.lines.get(i).map_or(0.0, |l| l.y0);
        let sys = dedup_shape_ys(&info.draws);
        let s0 = sys.first().copied().unwrap_or(0.0);
        let sl = sys.last().copied().unwrap_or(0.0);
        out.insert(name.clone(), vec![l0_x0, ly(0), ly(1), ly(2), ly(3), s0, sl, sys.len() as f32]);
    }
    out
}

/// TW5B1 (RB1): Multiple `<wp:wrapTopAndBottom/>` shapes in one paragraph (`behindDoc=1` or `0`, empty or 8-line para)
/// interleave at their `posOffset` bands instead of stacking at paragraph top.
#[test]
fn tw5b1_multiple_wrap_top_and_bottom_shapes_interleave_by_offset() {
    let docs = exported("b");
    let values = b_values();
    let truth = by_doc(table("b", "word.tsv"));
    let mut wrong = Vec::new();

    for doc in [
        "wb01-multi-wtb-empty-para-behind1",
        "wb02-multi-wtb-empty-para-behind0",
        "wb03-multi-wtb-8lines-interleave",
    ] {
        let v = &values[doc];
        let r = &truth[doc];
        let want_l1: f32 = r["l1_y0"].parse().unwrap();
        let want_l2: f32 = r["l2_y0"].parse().unwrap();
        let want_l3: f32 = r["l3_y0"].parse().unwrap();
        let want_sys: Vec<f32> = r["shape_ys"].split(',').map(|s| s.parse().unwrap()).collect();
        let got_sys = dedup_shape_ys(&docs[doc].draws);
        let lines_ok = (v[2] - want_l1).abs() <= 3.0
            && (v[3] - want_l2).abs() <= 3.0
            && (v[4] - want_l3).abs() <= 3.0;
        let shapes_ok = got_sys.len() == want_sys.len()
            && got_sys.iter().zip(&want_sys).all(|(g, w)| (g - w).abs() <= 3.0);
        if !(lines_ok && shapes_ok) {
            wrong.push(format!(
                "{doc}: got L1..3=({:.2},{:.2},{:.2}), shapes={got_sys:?}; Word 365 L1..3=({want_l1:.2},{want_l2:.2},{want_l3:.2}), shapes={want_sys:?}",
                v[2], v[3], v[4]
            ));
        }
    }
    assert!(wrong.is_empty(), "W5-B1 mismatches:\n{}", wrong.join("\n"));
}

/// TW5B2 (RB2): `<a:custGeom>` single-axis `<a:path>` (`w > 0, h == 0` or `w == 0, h > 0`) scales each axis
/// independently in `FormulaGeometry::outline` (no unscaled 2,540,000 EMU coordinates).
#[test]
fn tw5b2_custgeom_single_axis_outline_path_scales_independently() {
    let hline = FormulaGeometry {
        preset: None,
        adjust: Vec::new(),
        def: Arc::new(GeometryDef {
            paths: vec![GeometryPath {
                width: 2_540_000,
                height: 0,
                fill: PathFill::None,
                stroke: true,
                ops: vec![
                    PathOp::MoveTo("0".into(), "0".into()),
                    PathOp::LineTo("2540000".into(), "0".into()),
                ],
            }],
            ..Default::default()
        }),
    };
    let ho = hline.outline(200.0, 0.0);
    let hpts = &ho[0].subpaths[0].points;
    assert!(
        (hpts[1].0 - 200.0).abs() <= 0.1 && hpts[1].1.abs() <= 0.1,
        "w-only path must scale x to 200.0, got {:?}",
        hpts
    );

    let vline = FormulaGeometry {
        preset: None,
        adjust: Vec::new(),
        def: Arc::new(GeometryDef {
            paths: vec![GeometryPath {
                width: 0,
                height: 1_270_000,
                fill: PathFill::None,
                stroke: true,
                ops: vec![
                    PathOp::MoveTo("0".into(), "0".into()),
                    PathOp::LineTo("0".into(), "1270000".into()),
                ],
            }],
            ..Default::default()
        }),
    };
    let vo = vline.outline(0.0, 100.0);
    let vpts = &vo[0].subpaths[0].points;
    assert!(
        vpts[1].0.abs() <= 0.1 && (vpts[1].1 - 100.0).abs() <= 0.1,
        "h-only path must scale y to 100.0, got {:?}",
        vpts
    );
}

/// TW5B3 (RB3, RB4 — non-regression guards): single `wrapTopAndBottom` (`behindDoc=0/1`), `wrapSquare` (`behindDoc=1`),
/// and single-axis `<a:custGeom>` PDF rendering stay intact.
#[test]
fn tw5b3_single_wtb_behinddoc_wrapsquare_and_custgeom_pdf_guards() {
    let docs = exported("b");
    let values = b_values();
    let truth = by_doc(table("b", "word.tsv"));
    let mut wrong = Vec::new();

    for doc in ["wb04-single-wtb-behind0-guard", "wb05-single-wtb-behind1-guard"] {
        let v = &values[doc];
        let want_l1: f32 = truth[doc]["l1_y0"].parse().unwrap();
        if (v[2] - want_l1).abs() > 3.0 || (v[5] - 96.0).abs() > 2.0 {
            wrong.push(format!("{doc}: L1={:.2} (Word {want_l1:.2}), box_y0={:.2} (Word 96.0)", v[2], v[5]));
        }
    }
    let sq = &values["wb06-wrapsquare-behind1-guard"];
    if (sq[0] - 192.0).abs() > 3.0 {
        wrong.push(format!("wb06-wrapsquare-behind1-guard: L0 x0={:.2} (expected ~192.0)", sq[0]));
    }
    // wb07 horizontal line: width ~200 pt at y ~92 pt.
    let has_hline = docs["wb07-custgeom-hline-path-w-only"]
        .draws
        .iter()
        .any(|d| (d.width() - 200.0).abs() <= 3.0 && (d.y0 - 92.0).abs() <= 3.0);
    if !has_hline {
        wrong.push("wb07-custgeom-hline-path-w-only: missing 200pt horizontal line at y~92".into());
    }
    // wb08 vertical line: height ~100 pt at x ~100 pt.
    let has_vline = docs["wb08-custgeom-vline-path-h-only"]
        .draws
        .iter()
        .any(|d| (d.height() - 100.0).abs() <= 3.0 && (d.x0 - 100.0).abs() <= 3.0);
    if !has_vline {
        wrong.push("wb08-custgeom-vline-path-h-only: missing 100pt vertical line at x~100".into());
    }
    assert!(wrong.is_empty(), "W5-B guard failures:\n{}", wrong.join("\n"));
}

/// TW5B4 (RB3, RB4 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw5b4_untouched_b_cases_keep_baseline_golden() {
    let values = b_values();
    same_as_today(
        "b",
        &values,
        &[
            "wb04-single-wtb-behind0-guard",
            "wb05-single-wtb-behind1-guard",
            "wb06-wrapsquare-behind1-guard",
            "wb07-custgeom-hline-path-w-only",
            "wb08-custgeom-vline-path-h-only",
        ],
    );
}

// --- W5-C: <w:pBdr><w:between> ---

fn horiz_bars(info: &PdfDocInfo) -> Vec<&DrawItem> {
    let mut bars: Vec<&DrawItem> = info
        .draws
        .iter()
        .filter(|d| d.width() > 50.0 && d.height() < 3.0 && !is_white(d.rgba))
        .collect();
    bars.sort_by(|a, b| a.mid_y().total_cmp(&b.mid_y()));
    bars
}

/// `[non_white_bar_count, bar0_y, bar_last_y, l0_y0, l_last_y0]` for W5-C.
fn c_values() -> BTreeMap<String, Vec<f32>> {
    let docs = exported("c");
    let mut out = BTreeMap::new();
    for (name, info) in docs {
        let bars = horiz_bars(info);
        let b0 = bars.first().map_or(0.0, |b| b.mid_y());
        let bl = bars.last().map_or(0.0, |b| b.mid_y());
        let l0 = info.lines.first().map_or(0.0, |l| l.y0);
        let ll = info.lines.last().map_or(0.0, |l| l.y0);
        out.insert(name.clone(), vec![bars.len() as f32, b0, bl, l0, ll]);
    }
    out
}

/// TW5C1 (RC1): Consecutive `between`-only paragraphs (`wc01`) draw 3 purple horizontal bars at Word 365 `y`.
#[test]
fn tw5c1_between_only_paragraphs_draw_borders() {
    let docs = exported("c");
    let truth = by_doc(table("c", "word.tsv"));
    let doc = "wc01-between-only-0-0";
    let bars = horiz_bars(&docs[doc]);
    let want_ys: Vec<f32> = truth[doc]["bar_ys"].split(',').map(|s| s.parse().unwrap()).collect();
    assert_eq!(bars.len(), want_ys.len(), "{doc}: expected {} bars, got {}", want_ys.len(), bars.len());
    for (i, (b, &wy)) in bars.iter().zip(&want_ys).enumerate() {
        assert!((b.mid_y() - wy).abs() <= 1.5 && is_purple(b.rgba), "{doc} bar[{i}]: y={:.2} rgba={:?} vs Word {wy:.2}", b.mid_y(), b.rgba);
    }
}

/// TW5C2 (RC2): Vertical position `y_between = A_line_bottom + A.space_after + b.space` across `(sb, sa)` pairs
/// (`28/0`, `0/28`, `18/6`, and `top+between+bot` `12/0`).
#[test]
fn tw5c2_between_vertical_position_matches_a_bottom_plus_after_plus_space() {
    let docs = exported("c");
    let truth = by_doc(table("c", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in [
        "wc04-between-only-sb28-sa0",
        "wc05-between-only-sb0-sa28",
        "wc06-between-only-sb18-sa6",
        "wc07-top-between-bot-sb12-sa0",
    ] {
        let bars = horiz_bars(&docs[doc]);
        let want_ys: Vec<f32> = truth[doc]["bar_ys"].split(',').map(|s| s.parse().unwrap()).collect();
        let got_ys: Vec<f32> = bars.iter().map(|b| b.mid_y()).collect();
        let ok = got_ys.len() == want_ys.len() && got_ys.iter().zip(&want_ys).all(|(g, w)| (g - w).abs() <= 1.5);
        if !ok {
            wrong.push(format!("{doc}: got bars={got_ys:?}; Word 365={want_ys:?}"));
        }
    }
    assert!(wrong.is_empty(), "W5-C2 mismatches:\n{}", wrong.join("\n"));
}

/// TW5C3 (RC3): Upper paragraph `A` owns `<w:between>` across consecutive border groups (`wc08` purple->green->green,
/// `wc09` `T+B+purple` -> `T+B` -> `T+B+purple`).
#[test]
fn tw5c3_between_border_ownership_belongs_to_upper_paragraph() {
    let docs = exported("c");
    let truth = by_doc(table("c", "word.tsv"));
    let mut wrong = Vec::new();

    // wc08: 2 bars — bar[0] purple (P1.between), bar[1] green (P2.between).
    let b8 = horiz_bars(&docs["wc08-between-color-purple-green-green"]);
    let wy8: Vec<f32> = truth["wc08-between-color-purple-green-green"]["bar_ys"].split(',').map(|s| s.parse().unwrap()).collect();
    if b8.len() != 2 || !is_purple(b8[0].rgba) || !is_green(b8[1].rgba)
        || (b8[0].mid_y() - wy8[0]).abs() > 1.5 || (b8[1].mid_y() - wy8[1]).abs() > 1.5
    {
        wrong.push(format!("wc08: got {:?} (Word ys={wy8:?})", b8.iter().map(|b| (b.mid_y(), b.rgba)).collect::<Vec<_>>()));
    }

    // wc09: 3 bars — bar[0] blue (P1 top), bar[1] purple (P1-P2 between), NO P2-P3 bar, bar[2] red (P3 bottom).
    let b9 = horiz_bars(&docs["wc09-tb-between-then-tb-then-tb-between"]);
    let wy9: Vec<f32> = truth["wc09-tb-between-then-tb-then-tb-between"]["bar_ys"].split(',').map(|s| s.parse().unwrap()).collect();
    if b9.len() != 3 || !is_blue(b9[0].rgba) || !is_purple(b9[1].rgba) || !is_red(b9[2].rgba)
        || b9.iter().zip(&wy9).any(|(b, &w)| (b.mid_y() - w).abs() > 1.5)
    {
        wrong.push(format!("wc09: got {:?} (Word ys={wy9:?})", b9.iter().map(|b| (b.mid_y(), b.rgba)).collect::<Vec<_>>()));
    }

    assert!(wrong.is_empty(), "W5-C3 mismatches:\n{}", wrong.join("\n"));
}

/// TW5C4 (RC4, RC5 — non-regression guards): isolated single `between` para and `between` separated by a plain para
/// draw 0 bars with 0 extra vertical gap; 4-side white borders (`wc10`) keep exact line spacing.
#[test]
fn tw5c4_isolated_separated_and_white_border_guards() {
    let values = c_values();
    let truth = by_doc(table("c", "word.tsv"));
    let mut wrong = Vec::new();
    for doc in ["wc02-between-isolated-single-guard", "wc03-between-separated-plain-guard"] {
        let v = &values[doc];
        let want_last: f32 = truth[doc]["l_last_y0"].parse().unwrap();
        if v[0] != 0.0 || (v[4] - want_last).abs() > 2.0 {
            wrong.push(format!("{doc}: bars={}, l_last={:.2} (Word 0 bars, l_last={want_last:.2})", v[0], v[4]));
        }
    }
    let v10 = &values["wc10-4side-white-borders-guard"];
    let want_10: f32 = truth["wc10-4side-white-borders-guard"]["l_last_y0"].parse().unwrap();
    if (v10[4] - want_10).abs() > 2.0 {
        wrong.push(format!("wc10: l_last={:.2} (Word {want_10:.2})", v10[4]));
    }
    assert!(wrong.is_empty(), "W5-C guard failures:\n{}", wrong.join("\n"));
}

/// TW5C5 (RC4, RC5 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw5c5_untouched_c_cases_keep_baseline_golden() {
    let values = c_values();
    same_as_today(
        "c",
        &values,
        &[
            "wc02-between-isolated-single-guard",
            "wc03-between-separated-plain-guard",
            "wc10-4side-white-borders-guard",
        ],
    );
}

// --- W5-E: Tracked changes on list items (W5-E1 / W5-E2) ---

fn p2_label_is_colored(info: &PdfDocInfo) -> bool {
    // P2 baseline is ~86-98pt (y0 ~86, baseline ~96); list label sits at x in [85..106].
    // `ibis_pdf` renders embedded font glyphs as filled `DrawPath` outlines (height >= 2.5pt, distinct from
    // < 2pt underline/strike strokes) rather than `DrawGlyphRun`.
    let in_runs = info
        .runs
        .iter()
        .any(|r| r.x >= 85.0 && r.x <= 106.0 && r.y >= 82.0 && r.y <= 102.0 && !is_black(r.rgba));
    let in_glyph_paths = info.draws.iter().any(|d| {
        d.x0 >= 85.0
            && d.x1 <= 106.0
            && d.y0 >= 82.0
            && d.y1 <= 102.0
            && d.height() >= 2.5
            && !is_black(d.rgba)
    });
    in_runs || in_glyph_paths
}

fn p2_label_decor_min_x0(info: &PdfDocInfo) -> f32 {
    info.draws
        .iter()
        .filter(|d| d.width() > 4.0 && d.height() < 3.0 && d.y0 >= 86.0 && d.y0 <= 102.0)
        .map(|d| d.x0)
        .fold(f32::INFINITY, f32::min)
}

fn label_zone_text_on_line(info: &PdfDocInfo, line_idx: usize) -> String {
    let Some(l) = info.lines.get(line_idx) else { return String::new() };
    l.chars.iter().filter(|c| c.rect_pt.x0 < 107.0).map(|c| c.ch).collect()
}

/// `[all_lines, all_p2_colored(0/1), all_p2_decor_x0(0 if none), all_l1_y0, none_lines]` for W5-E.
fn e_values() -> BTreeMap<String, Vec<f32>> {
    let all = exported_with("e", true);
    let none = exported_with("e", false);
    let mut out = BTreeMap::new();
    for (name, info) in all {
        let colored = if p2_label_is_colored(info) { 1.0 } else { 0.0 };
        let dx0 = p2_label_decor_min_x0(info);
        let dx0 = if dx0.is_finite() { dx0 } else { 0.0 };
        let l1_y0 = info.lines.get(1).map_or(0.0, |l| l.y0);
        let none_n = none[name].lines.len() as f32;
        out.insert(name.clone(), vec![info.lines.len() as f32, colored, dx0, l1_y0, none_n]);
    }
    out
}

/// TW5E1 (RE1): `p.mark_revision` (`ins`/`del`) decorates `LABEL` + `Unit::ListTab` (`x0 <= 92pt`) in All Markup,
/// even when body runs are plain (`we03`, `we04`).
#[test]
fn tw5e1_mark_revision_decorates_list_label_and_list_tab_in_all_markup() {
    let all = exported_with("e", true);
    let mut wrong = Vec::new();
    for doc in [
        "we01-bullet-ppr-ins",
        "we02-bullet-ppr-del",
        "we03-num-ppr-ins-only-plain-body",
        "we04-num-ppr-del-only-plain-body",
    ] {
        let info = &all[doc];
        let colored = p2_label_is_colored(info);
        let dx0 = p2_label_decor_min_x0(info);
        // Must have a decoration stroke reaching into the label/list-tab zone (x0 ~90pt, spanning toward 108pt).
        let covers_tab = info.draws.iter().any(|d| {
            d.width() > 4.0 && d.height() < 3.0 && d.y0 >= 86.0 && d.y0 <= 102.0 && d.x0 <= 94.0 && d.x1 >= 106.0
        });
        if !colored || !dx0.is_finite() || dx0 > 94.0 || !covers_tab {
            wrong.push(format!("{doc}: p2_label_colored={colored}, min_decor_x0={dx0:.2}, covers_label_and_tab={covers_tab}"));
        }
    }
    // On we03 / we04, body text runs (x >= 107) must stay black!
    for doc in ["we03-num-ppr-ins-only-plain-body", "we04-num-ppr-del-only-plain-body"] {
        let info = &all[doc];
        let body_colored = info
            .runs
            .iter()
            .any(|r| r.x >= 107.0 && r.y >= 82.0 && r.y <= 102.0 && !is_black(r.rgba))
            || info.draws.iter().any(|d| {
                d.x0 >= 107.0 && d.y0 >= 82.0 && d.y1 <= 102.0 && d.height() >= 2.5 && !is_black(d.rgba)
            });
        if body_colored {
            wrong.push(format!("{doc}: plain body run on P2 must stay black"));
        }
    }
    assert!(wrong.is_empty(), "W5-E1 mismatches:\n{}", wrong.join("\n"));
}

/// TW5E2 (RE2): Original/Final dual counters + All Markup dual numbering (`2.3.` / `3.2.`) + `moveFrom`/`moveTo`
/// (`orig==final==3.` single black on P4) + No Markup Final numbering (`we08` P3=`2.`, `we09` P3=`2.`, P4=`3.`).
#[test]
fn tw5e2_revised_numbered_list_dual_counters_and_dual_labels() {
    let all = exported_with("e", true);
    let none = exported_with("e", false);
    let mut wrong = Vec::new();

    // we07 (inserted P2): All Markup P3 label zone shows dual "2.3.", No Markup P3 shows "3.".
    let p3_07 = label_zone_text_on_line(&all["we07-num-ppr-ins-dual"], 2);
    if p3_07 != "2.3." {
        wrong.push(format!("we07 All Markup P3 label: got {p3_07:?}, expected \"2.3.\""));
    }

    // we08 (deleted P2): All Markup P3 label zone shows dual "3.2.", No Markup has 2 lines with P2 label "2.".
    let p3_08 = label_zone_text_on_line(&all["we08-num-ppr-del-dual"], 2);
    if p3_08 != "3.2." {
        wrong.push(format!("we08 All Markup P3 label: got {p3_08:?}, expected \"3.2.\""));
    }
    let n08 = &none["we08-num-ppr-del-dual"];
    let n08_last = label_zone_text_on_line(n08, n08.lines.len().saturating_sub(1));
    if n08.lines.len() != 2 || n08_last != "2." {
        wrong.push(format!("we08 No Markup: got {} lines, last label {n08_last:?} (expected 2 lines, label \"2.\")", n08.lines.len()));
    }

    // we09 (moveFrom P2 + moveTo P3 + plain P4): All Markup P3="2." colored, P4="3." single black; No Markup P2="2.", P3="3.".
    let a09 = &all["we09-num-movefrom-moveto"];
    let a09_p3 = label_zone_text_on_line(a09, 2);
    let a09_p4 = label_zone_text_on_line(a09, 3);
    if a09_p3 != "2." || a09_p4 != "3." {
        wrong.push(format!("we09 All Markup: got P3={a09_p3:?}, P4={a09_p4:?} (expected \"2.\", \"3.\")"));
    }
    let n09 = &none["we09-num-movefrom-moveto"];
    let n09_p2 = label_zone_text_on_line(n09, 1);
    let n09_p3 = label_zone_text_on_line(n09, 2);
    if n09.lines.len() != 3 || n09_p2 != "2." || n09_p3 != "3." {
        wrong.push(format!("we09 No Markup: got {} lines, P2={n09_p2:?}, P3={n09_p3:?} (expected 3 lines, \"2.\", \"3.\")", n09.lines.len()));
    }

    assert!(wrong.is_empty(), "W5-E2 mismatches:\n{}", wrong.join("\n"));
}

/// TW5E3 (RE3, RE4 — non-regression guards): run-only `<w:ins>`/`<w:del>` without `pPr/rPr/ins|del` keeps black
/// undecorated list labels (`we05`, `we06`), and plain paragraph `pPr/rPr/del` keeps 2 separate lines in All Markup (`we10`).
#[test]
fn tw5e3_run_only_revisions_and_plain_para_del_guards() {
    let all = exported_with("e", true);
    let mut wrong = Vec::new();
    for doc in ["we05-num-run-ins-only-guard", "we06-num-run-del-only-guard"] {
        let info = &all[doc];
        if p2_label_is_colored(info) {
            wrong.push(format!("{doc}: run-only revision must NOT color list label"));
        }
        let dx0 = p2_label_decor_min_x0(info);
        if dx0.is_finite() && dx0 < 105.0 {
            wrong.push(format!("{doc}: run-only revision must NOT decorate label/list-tab (min_x0={dx0:.2})"));
        }
        let p3 = label_zone_text_on_line(info, 2);
        if p3 != "3." {
            wrong.push(format!("{doc}: P3 label got {p3:?}, expected \"3.\""));
        }
    }
    let e10 = &all["we10-plain-para-ppr-del-guard"];
    if e10.lines.len() != 2 || (e10.lines[1].y0 - e10.lines[0].y0) < 10.0 {
        wrong.push(format!("we10-plain-para-ppr-del-guard: expected 2 separate lines in All Markup, got {}", e10.lines.len()));
    }
    assert!(wrong.is_empty(), "W5-E guard failures:\n{}", wrong.join("\n"));
}

/// TW5E4 (RE3, RE4 — baseline golden guard).
#[test]
#[cfg_attr(not(windows), ignore = "golden.<os>.tsv not yet recorded on this OS")]
fn tw5e4_untouched_e_cases_keep_baseline_golden() {
    let values = e_values();
    same_as_today(
        "e",
        &values,
        &[
            "we05-num-run-ins-only-guard",
            "we06-num-run-del-only-guard",
            "we10-plain-para-ppr-del-guard",
        ],
    );
}

/// TW5E5 (RE2 with `w:pPrChange`): a paragraph a tracked formatting change put in the list shows its number now alone and is not counted for the
/// original numbers after it; one that was in a list before (by its own `w:numPr`, its style or what the style is based on) keeps both numbers.
/// One moved away has the number it would have alone.
/// Every line, in All Markup and in No Markup, is Word's (`word.tsv`: the lines' text without spaces).
#[test]
fn tw5e5_numbers_of_paragraphs_with_a_tracked_formatting_change() {
    let all = exported_with("e-format", true);
    let none = exported_with("e-format", false);
    let word = by_doc(table("e-format", "word.tsv"));
    let lines = |info: &PdfDocInfo| {
        let texts: Vec<String> = info.lines.iter().map(|l| l.text().split_whitespace().collect()).collect();
        texts.join("|")
    };
    let mut wrong = Vec::new();
    for (doc, row) in &word {
        for (view, exports, column) in [("All Markup", all, "all_lines"), ("No Markup", none, "none_lines")] {
            let got = lines(&exports[doc]);
            if got != row[column] {
                wrong.push(format!("{doc} {view}: got {got:?}, Word {:?}", row[column]));
            }
        }
    }
    assert!(wrong.is_empty(), "W5-E2 with w:pPrChange:\n{}", wrong.join("\n"));
}

/// Fixture completeness guard: ensures every Wave 5 fixture listed in `cases.tsv` and `word.tsv` exists.
#[test]
fn the_fixtures_cover_the_design() {
    for (part, expected) in [("a", 14usize), ("b", 8), ("c", 10), ("e", 10), ("e-format", 12)] {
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

/// Writes this OS's baseline goldens (`golden.<os>.tsv`) for all four Wave 5 parts.
#[test]
#[ignore = "tool: IBIS_400_WRITE_GOLDEN=1"]
fn write_this_os_golden() {
    assert_eq!(std::env::var("IBIS_400_WRITE_GOLDEN").as_deref(), Ok("1"));
    write_golden("a", &a_values());
    write_golden("b", &b_values());
    write_golden("c", &c_values());
    write_golden("e", &e_values());
}
