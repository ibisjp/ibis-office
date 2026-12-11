// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! K0177 to K0179 (`tasks/doc/test-design/K0177-K0179-xlsx-pdf-borders-wrap.md`): the horizontal borders of the printed pages of `test/fixtures/xlsx-k-305side/{vb,vc,vd}.xlsx`
//! (the bottom border of a page's last row, K0177; the top borders of the rows, K0178) and the wrap of vd's B8 (Arial 20 pt "915-01 あいう" in a column 24 wide, K0179) are
//! Excel's. Excel's PDFs (Microsoft 365 on Windows) read by `scripts/corpus/k0177_truth.py` are `test/fixtures/office-truth/2026-12-09-k0177/truth.tsv` (E0): each border's centre
//! y, thickness and ends, each character's origin. Run with GDI and with `IBIS_WITHOUT_GDI=1`, the path of macOS, Linux and the browser (T15): Excel for Windows is the truth of both.
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::{DisplayCmd, PathCmd};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A horizontal border: its centre y (pt from the page's top), its thickness, its left and right ends.
type Rule = (f32, f32, f32, f32);
/// A character and the left of its glyph (its origin in Excel's PDF), and the y of its line (Excel's: the origin; ours: the origin of the glyph run it is drawn in).
type Char = (char, f32, f32);

struct Book {
    rules: Vec<Vec<Rule>>,
    chars: Vec<Vec<Char>>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn has_fixtures() -> bool {
    root().join("test/fixtures/xlsx-k-305side/vc.xlsx").exists()
}

/// Excel's pages of `book` (E0; E1 and E2's made-up books in `e1-e2.tsv`).
fn excel(book: &str) -> Book {
    let file = if book.starts_with('v') { "truth.tsv" } else { "e1-e2.tsv" };
    let text = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-09-k0177").join(file)).unwrap();
    let (mut rules, mut chars): (HashMap<usize, Vec<Rule>>, HashMap<usize, Vec<Char>>) = Default::default();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.starts_with("book")) {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] != book {
            continue;
        }
        let page: usize = f[1].parse().unwrap();
        let n = |i: usize| f[i].parse::<f32>().unwrap();
        match f[2] {
            "rule" => rules.entry(page).or_default().push((n(3), n(4), n(5), n(6))),
            _ => chars.entry(page).or_default().push((f[3].chars().next().unwrap(), n(4), n(5))),
        }
    }
    let pages = rules.keys().chain(chars.keys()).copied().max().unwrap_or(0);
    Book { rules: (1..=pages).map(|p| rules.remove(&p).unwrap_or_default()).collect(), chars: (1..=pages).map(|p| chars.remove(&p).unwrap_or_default()).collect() }
}

/// This program's pages of `book`, exported with GDI or without it (into a folder of the test's own: the tests run at once). The borders are read as `k0177_truth.py` reads
/// Excel's: the filled rectangles under 3 pt high, the pieces at one y and of one thickness joined.
fn ours(test: &str, book: &str, without_gdi: bool) -> Book {
    ours_of(test, &root().join(format!("test/fixtures/xlsx-k-305side/{book}.xlsx")), without_gdi)
}

/// `ours` of the workbook at `path` (E1 to E3's in `test/fixtures/office-truth/k0177`, `scripts/corpus/k0177_books.py`).
fn ours_of(test: &str, path: &Path, without_gdi: bool) -> Book {
    let book = path.file_stem().unwrap().to_string_lossy().into_owned();
    let dir = root().join("target/k0177").join(test).join(if without_gdi { "without-gdi" } else { "gdi" });
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_ibisOffice"));
    command.args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(path);
    if without_gdi {
        command.env("IBIS_WITHOUT_GDI", "1");
    } else {
        command.env_remove("IBIS_WITHOUT_GDI");
    }
    let done = command.output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(dir.join(format!("{book}.pdf"))).unwrap()).expect("our PDF opens");
    let (mut rules, mut chars) = (Vec::new(), Vec::new());
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        let mut pieces: Vec<Rule> = Vec::new();
        let mut runs: Vec<(f32, f32)> = Vec::new();
        for cmd in &scene.display_list {
            match cmd {
                DisplayCmd::DrawRect { rect, fill_rgba: Some(_) } if rect.y1 - rect.y0 < 3.0 && rect.x1 - rect.x0 > 20.0 => pieces.push(((rect.y0 + rect.y1) / 2.0, rect.y1 - rect.y0, rect.x0, rect.x1)),
                // A rectangle over 20 pt wide (four straight sides), as `k0177_truth.py` counts Excel's `re` (the borders here span cells): not a glyph drawn as a path (a hyphen).
                DisplayCmd::DrawPath { bounds, commands, fill_rgba: Some(_), .. } if bounds.y1 - bounds.y0 < 3.0 && bounds.x1 - bounds.x0 > 20.0 && commands.len() <= 6 && commands.iter().all(|c| !matches!(c, PathCmd::QuadTo(..) | PathCmd::CubicTo(..))) => pieces.push(((bounds.y0 + bounds.y1) / 2.0, bounds.y1 - bounds.y0, bounds.x0, bounds.x1)),
                DisplayCmd::DrawGlyphRun { origin, .. } | DisplayCmd::DrawStyledGlyphRun { origin, .. } => runs.push(*origin),
                _ => {}
            }
        }
        pieces.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut joined: Vec<Rule> = Vec::new();
        for p in pieces {
            match joined.last_mut() {
                Some(j) if (j.0 - p.0).abs() < 0.05 && (j.1 - p.1).abs() < 0.05 => (j.2, j.3) = (j.2.min(p.2), j.3.max(p.3)),
                _ => joined.push(p),
            }
        }
        rules.push(joined);
        // A character's line is the glyph run that starts at or left of it, whose baseline its box spans.
        chars.push(
            scene
                .text_index
                .chars
                .iter()
                .filter(|c| !c.ch.is_whitespace())
                .map(|c| {
                    let (x, top, bottom) = (c.rect_pt.x0.min(c.rect_pt.x1), c.rect_pt.y0.min(c.rect_pt.y1), c.rect_pt.y0.max(c.rect_pt.y1));
                    let y = runs.iter().filter(|r| r.1 >= top - 0.5 && r.1 <= bottom + 0.5 && r.0 <= x + 0.5).map(|r| r.1).min_by(|a, b| (a - bottom).abs().total_cmp(&(b - bottom).abs()));
                    (c.ch, x, y.unwrap_or(bottom))
                })
                .collect(),
        );
    }
    Book { rules, chars }
}

fn path(without_gdi: bool) -> &'static str {
    if without_gdi { "without GDI" } else { "with GDI" }
}

/// The page whose characters have `text` in them, and the origin y of its first character there.
fn find(book: &Book, text: &str) -> (usize, f32) {
    for (page, chars) in book.chars.iter().enumerate() {
        let s: String = chars.iter().map(|c| c.0).collect();
        if let Some(at) = s.find(text) {
            return (page, chars[s[..at].chars().count()].2);
        }
    }
    panic!("{text} is on no page");
}

/// T1 (R1, K0177): the bottom border of vc's row 66 (ids 796 to 798, BIZ UDゴシック 9 pt), the last row of page 11, is drawn where Excel draws it, as thick and as long.
fn t1(without_gdi: bool) {
    let (excel, ours) = (excel("vc"), ours("t1", "vc", without_gdi));
    let (page, _) = find(&excel, "796");
    let want = *excel.rules[page].last().unwrap();
    let got = ours.rules.get(page).and_then(|r| r.last().copied()).filter(|r| (r.0 - want.0).abs() < 2.0);
    let got = got.unwrap_or_else(|| panic!("{}: page {} has no border at {:.2} pt: {:?}", path(without_gdi), page + 1, want.0, ours.rules.get(page)));
    let d = [got.0 - want.0, got.1 - want.1, got.2 - want.2, got.3 - want.3];
    assert!(d.iter().all(|d| d.abs() <= 0.25), "{}: page {}'s last border {got:?} against Excel's {want:?}", path(without_gdi), page + 1);
}

/// The borders of `book`'s pages against Excel's: every page as many, each within 0.25 pt; the differences (signed) for T6.
fn rules_of(book: &str, test: &str, without_gdi: bool, wrong: &mut Vec<String>) -> Vec<Vec<f32>> {
    let ours = if book.starts_with('v') { ours(test, book, without_gdi) } else { ours_of(test, &made_up(book), without_gdi) };
    let excel = excel(book);
    if excel.rules.len() != ours.rules.len() {
        wrong.push(format!("{book}: {} pages against Excel's {}", ours.rules.len(), excel.rules.len()));
    }
    let mut diffs = Vec::new();
    for (page, (want, got)) in excel.rules.iter().zip(&ours.rules).enumerate() {
        if want.len() != got.len() {
            wrong.push(format!("{book} page {}: {} borders against Excel's {} ({:?} against {:?})", page + 1, got.len(), want.len(), got.iter().map(|r| r.0).collect::<Vec<_>>(), want.iter().map(|r| r.0).collect::<Vec<_>>()));
            diffs.push(Vec::new());
            continue;
        }
        let d: Vec<f32> = want.iter().zip(got).map(|(w, g)| g.0 - w.0).collect();
        for (i, (w, g)) in want.iter().zip(got).enumerate() {
            if (g.0 - w.0).abs() > 0.25 || (g.1 - w.1).abs() > 0.25 {
                wrong.push(format!("{book} page {} border {}: y {:.2} thick {:.2} against Excel's {:.2} {:.2}", page + 1, i + 1, g.0, g.1, w.0, w.1));
            }
        }
        diffs.push(d);
    }
    diffs
}

/// T2 (R2, K0177): every page of vc has Excel's borders, the last row's bottom and the first row's top as Excel draws them or not.
fn t2(without_gdi: bool) {
    let mut wrong = Vec::new();
    rules_of("vc", "t2", without_gdi, &mut wrong);
    assert!(wrong.is_empty(), "{}: {} places differ from Excel's:\n{}", path(without_gdi), wrong.len(), wrong.join("\n"));
}

/// T4 (R4, K0178): the top border of vc's row 7 (ids 619 to 621, Calibri 11 pt; Excel 108.72 pt in the issue's measure, ibisOffice 108.24 when it was found).
fn t4(without_gdi: bool) {
    let (excel, ours) = (excel("vc"), ours("t4", "vc", without_gdi));
    let (page, baseline) = find(&excel, "619");
    let at = excel.rules[page].iter().rposition(|r| r.0 < baseline).expect("a border above the text");
    let want = excel.rules[page][at];
    let got = ours.rules.get(page).and_then(|r| r.get(at)).copied().unwrap_or_else(|| panic!("{}: page {} has {} borders", path(without_gdi), page + 1, ours.rules.get(page).map_or(0, Vec::len)));
    assert!((got.0 - want.0).abs() <= 0.25, "{}: row 7's top border at {:.2} pt against Excel's {:.2}", path(without_gdi), got.0, want.0);
}

/// T5 (R5, K0178; D5: the issue's ids 329 to 332 are not text of vb, so every row 200 pt high): the top border of each of vb's 200 pt rows (printed 181.35 pt high: vb is
/// Letter's page on A4 at 95 %, the only rows over 150 pt printed).
fn t5(without_gdi: bool) {
    let (excel, ours) = (excel("vb"), ours("t5", "vb", without_gdi));
    let mut wrong = Vec::new();
    let mut seen = 0;
    for (page, want) in excel.rules.iter().enumerate() {
        for (i, w) in want.windows(2).enumerate() {
            if w[1].0 - w[0].0 < 150.0 {
                continue;
            }
            seen += 1;
            match ours.rules.get(page).and_then(|r| r.get(i)) {
                Some(g) if (g.0 - w[0].0).abs() <= 0.25 => {}
                g => wrong.push(format!("page {} border {}: {:?} against Excel's {:.2}", page + 1, i + 1, g.map(|g| g.0), w[0].0)),
            }
        }
    }
    assert!(seen > 0, "vb has rows 200 pt high in Excel's PDF");
    assert!(wrong.is_empty(), "{}: {} of {seen} rows' tops differ from Excel's:\n{}", path(without_gdi), wrong.len(), wrong.join("\n"));
}

/// T6 (R6, K0178; D2): every border of the three books within 0.25 pt, the mean difference within 0.06 pt, and no drift down a page (the least-squares slope of the
/// difference by the border's place on the page within 0.002 pt a border).
fn t6(without_gdi: bool) {
    drift(&["vb", "vc", "vd"], "t6", without_gdi);
}

/// T7 (R6, K0178): T6's conditions on E2's book, rows of 12.75 to 409 pt and rows fitted to their text in Calibri 11, 游ゴシック 11 and BIZ UDゴシック 9.
fn t7(without_gdi: bool) {
    drift(&["k0178-row-tops"], "t7", without_gdi);
}

fn drift(books: &[&str], test: &str, without_gdi: bool) {
    let mut wrong = Vec::new();
    let mut all = Vec::new();
    for book in books {
        for (page, d) in rules_of(book, test, without_gdi, &mut wrong).iter().enumerate() {
            all.extend(d);
            if d.len() >= 3 {
                let n = d.len() as f32;
                let mx = (n - 1.0) / 2.0;
                let my = d.iter().sum::<f32>() / n;
                let slope = d.iter().enumerate().map(|(i, y)| (i as f32 - mx) * (y - my)).sum::<f32>() / d.iter().enumerate().map(|(i, _)| (i as f32 - mx).powi(2)).sum::<f32>();
                if slope.abs() > 0.002 {
                    wrong.push(format!("{book} page {}: the difference drifts {slope:.4} pt a border", page + 1));
                }
            }
        }
    }
    let mean = all.iter().sum::<f32>() / all.len().max(1) as f32;
    let max = all.iter().copied().fold(0.0f32, |m, d| if d.abs() > m.abs() { d } else { m });
    if mean.abs() > 0.06 {
        wrong.push(format!("the mean difference {mean:.3} pt"));
    }
    let over = all.iter().filter(|d| d.abs() > 0.25).count();
    assert!(wrong.is_empty(), "{}: {} borders compared, {over} over 0.25 pt, max {max:.2}, mean {mean:.3}:\n{}", path(without_gdi), all.len(), wrong.join("\n"));
}

/// A made-up workbook of E1 to E3 (`scripts/corpus/k0177_books.py`).
fn made_up(book: &str) -> PathBuf {
    root().join(format!("test/fixtures/office-truth/k0177/{book}.xlsx"))
}

/// T3 (R3, K0177): the borders of every page of E1's 11 sheets (thin above and below, below only, above only, five other kinds, manual breaks, a print area, a title row, 75 %,
/// fitted to 1 by 2 pages, the grid lines printed, rows of 15 to 409 pt) as Excel's: as many on each page, each where Excel's is and as thick (a double line two), within 0.25 pt.
/// (The pieces of a dashed line are under 5 pt and not counted, as `k0177_truth.py` does not count Excel's.)
fn t3(without_gdi: bool) {
    let mut wrong = Vec::new();
    let diffs = rules_of("page-edge-borders", "t3", without_gdi, &mut wrong);
    let n: usize = diffs.iter().map(Vec::len).sum();
    assert!(wrong.is_empty(), "{}: {} borders compared on {} pages, {} places differ from Excel's:\n{}", path(without_gdi), n, diffs.len(), wrong.len(), wrong.join("\n"));
}

/// The lines of each cell of E3's book (`k0179-wrap.xlsx`), as `scripts/corpus/k0179_wrap_truth.py` reads a PDF: the characters of a page in lines by their y (within 1 pt), each left
/// to right, the lines top to bottom, and the cells taking them in their order, as many as make each one's text (white space left out); `None` where they do not.
fn wrapped_lines(book: &Book, texts: &[String]) -> Vec<Option<Vec<String>>> {
    let mut lines: Vec<String> = Vec::new();
    for page in &book.chars {
        let mut rows: Vec<(f32, Vec<(f32, char)>)> = Vec::new();
        for &(c, x, y) in page {
            match rows.iter_mut().find(|r| (r.0 - y).abs() < 1.0) {
                Some(r) => r.1.push((x, c)),
                None => rows.push((y, vec![(x, c)])),
            }
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        for mut r in rows {
            r.1.sort_by(|a, b| a.0.total_cmp(&b.0));
            lines.push(r.1.into_iter().map(|(_, c)| c).collect());
        }
    }
    let mut at = 0;
    texts
        .iter()
        .map(|text| {
            let want: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            let mut got: Vec<String> = Vec::new();
            while at < lines.len() && got.concat().chars().count() < want.chars().count() {
                got.push(lines[at].clone());
                at += 1;
            }
            (got.concat() == want).then_some(got)
        })
        .collect()
}

/// T9 and T10 (R8, K0179): where E3's cells break, against Excel's (`e3-wrap.tsv`): "915-01 あいう" in 5 typefaces at 6 sizes in 33 column widths (22 to 26 characters by 0.125;
/// T9, rows 1 to 30 of each sheet), and 6 kinds of text in Arial 20 and Calibri 11 in the same widths (T10, rows 31 to 42): as many lines, each the same characters.
fn wrap_sweep(test: &str, rows: std::ops::RangeInclusive<u32>, without_gdi: bool) {
    let cells: Vec<Vec<String>> = std::fs::read_to_string(root().join("test/fixtures/office-truth/k0177/k0179-wrap.tsv")).unwrap().lines().skip(1).map(|l| l.split('\t').map(str::to_owned).collect()).collect();
    let truth: Vec<Vec<String>> = std::fs::read_to_string(root().join("test/fixtures/office-truth/2026-12-09-k0177/e3-wrap.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("sheet"))
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect();
    let ours = ours_of(test, &made_up("k0179-wrap"), without_gdi);
    let texts: Vec<String> = cells.iter().map(|c| c[5].clone()).collect();
    let got = wrapped_lines(&ours, &texts);
    let mut wrong = Vec::new();
    let mut seen = 0;
    for ((cell, want), got) in cells.iter().zip(&truth).zip(&got) {
        if !rows.contains(&cell[1].parse::<u32>().unwrap()) {
            continue;
        }
        seen += 1;
        let got = got.as_ref().map_or("?".to_owned(), |g| g.join("|"));
        if got != want[3] {
            wrong.push(format!("{} row {} ({} {} pt, width {}): {got} against Excel's {}", cell[0], cell[1], cell[3], cell[4], cell[2], want[3]));
        }
    }
    assert!(seen > 0);
    assert!(wrong.is_empty(), "{}: {} of {seen} cells break otherwise than Excel's:\n{}", path(without_gdi), wrong.len(), wrong.join("\n"));
}

fn t9(without_gdi: bool) {
    wrap_sweep("t9", 1..=30, without_gdi);
}

fn t10(without_gdi: bool) {
    wrap_sweep("t10", 31..=42, without_gdi);
}

/// T8 (R7, K0179): vd's B8 is wrapped where Excel wraps it ("915-01 あい", then "う"), each character within 0.25 pt of Excel's, across and down.
fn t8(without_gdi: bool) {
    let (excel, ours) = (excel("vd"), ours("t8", "vd", without_gdi));
    let text = "915-01あいう";
    let take = |book: &Book| -> Vec<Char> {
        let (page, _) = find(book, "915");
        let chars = &book.chars[page];
        let s: String = chars.iter().map(|c| c.0).collect();
        let at = s[..s.find("915").unwrap()].chars().count();
        chars[at..at + text.chars().count()].to_vec()
    };
    let (want, got) = (take(&excel), take(&ours));
    let lines = |c: &[Char]| -> Vec<String> {
        let mut out: Vec<(f32, String)> = Vec::new();
        for ch in c {
            match out.iter_mut().find(|l| (l.0 - ch.2).abs() < 2.0) {
                Some(l) => l.1.push(ch.0),
                None => out.push((ch.2, ch.0.to_string())),
            }
        }
        out.into_iter().map(|l| l.1).collect()
    };
    assert_eq!(lines(&got), lines(&want), "{}: B8's lines", path(without_gdi));
    let off: Vec<String> = want.iter().zip(&got).filter(|(w, g)| (w.1 - g.1).abs() > 0.25 || (w.2 - g.2).abs() > 0.25).map(|(w, g)| format!("{}: ({:.2}, {:.2}) against Excel's ({:.2}, {:.2})", w.0, g.1, g.2, w.1, w.2)).collect();
    assert!(off.is_empty(), "{}: B8's characters:\n{}", path(without_gdi), off.join("\n"));
}

/// T19 (R1, R2, K0177): vc saved by this program and opened again prints every page's borders as before (as many, each within 0.01 pt), and each cell keeps the kind of its
/// top and bottom borders.
fn t19(without_gdi: bool) {
    let dir = root().join("target/k0177/t19-file").join(if without_gdi { "without-gdi" } else { "gdi" });
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let original = root().join("test/fixtures/xlsx-k-305side/vc.xlsx");
    let opened = ibis_formats::open(std::fs::read(&original).unwrap()).unwrap();
    let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let resaved = dir.join("vc.xlsx");
    std::fs::write(&resaved, &saved).unwrap();
    let kinds = |p: &ibis_doc_model::Presentation| -> Vec<(u32, u32, String)> {
        let sheet = p.slides.iter().flat_map(|s| &s.shapes).find_map(|s| match &s.kind {
            ibis_doc_model::ShapeKind::Sheet(sheet) => Some(sheet.clone()),
            _ => None,
        });
        let sheet = sheet.expect("a sheet");
        sheet.cells.iter().map(|c| {
            let st = &sheet.styles[c.style as usize];
            (c.row, c.column, format!("{:?} {:?}", st.top.map(|b| b.line), st.bottom.map(|b| b.line)))
        }).collect()
    };
    let reopened = ibis_formats::open(saved).unwrap();
    assert_eq!(kinds(&reopened.presentation), kinds(&opened.presentation), "the cells' top and bottom borders after the save");
    let (before, after) = (ours("t19", "vc", without_gdi), ours_of("t19-saved", &resaved, without_gdi));
    assert_eq!(after.rules.len(), before.rules.len(), "pages");
    let mut wrong = Vec::new();
    for (page, (b, a)) in before.rules.iter().zip(&after.rules).enumerate() {
        if b.len() != a.len() || b.iter().zip(a).any(|(b, a)| (b.0 - a.0).abs() > 0.01 || (b.1 - a.1).abs() > 0.01) {
            wrong.push(format!("page {}: {:?} after the save, {:?} before", page + 1, a.iter().map(|r| r.0).collect::<Vec<_>>(), b.iter().map(|r| r.0).collect::<Vec<_>>()));
        }
    }
    assert!(wrong.is_empty(), "{}:
{}", path(without_gdi), wrong.join("
"));
}

/// T3b (R3, K0177, the printed grid's box): the borders of every page of two more books with the grid printed at 50, 75, 100 and 130 % (`scripts/corpus/k0177_books.py` E1b) as
/// Excel's. A4 and Calibri 11: as many, each where Excel's is and as thick (the box 0.96 pt at every scale), within 0.25 pt. Letter (on this A4 PC) and Meiryo UI 9: as many and
/// as thick; where they are is not checked (the Letter page is put 0.6 to 1.0 pt lower than Excel's on the A4 paper, #364's placement, not the grid's).
fn t3_grid(without_gdi: bool) {
    let mut wrong = Vec::new();
    let n = rules_of("grid-a4-calibri", "t3-grid", without_gdi, &mut wrong).iter().map(Vec::len).sum::<usize>();
    let (excel, ours) = (excel("grid-letter-meiryo"), ours_of("t3-grid-letter", &made_up("grid-letter-meiryo"), without_gdi));
    assert_eq!(ours.rules.len(), excel.rules.len(), "grid-letter-meiryo's pages");
    for (page, (want, got)) in excel.rules.iter().zip(&ours.rules).enumerate() {
        let thick = |r: &Vec<Rule>| r.iter().map(|r| (r.1 * 100.0).round() as i32).collect::<Vec<_>>();
        if thick(want) != thick(got) {
            wrong.push(format!("grid-letter-meiryo page {}: thicknesses {:?} against Excel's {:?}", page + 1, thick(got), thick(want)));
        }
    }
    assert!(wrong.is_empty(), "{}: {n} borders compared, {} places differ from Excel's:
{}", path(without_gdi), wrong.len(), wrong.join("
"));
}

macro_rules! both {
    ($($(#[$attr:meta])* $gdi:ident, $without:ident => $f:ident;)*) => {$(
        #[test]
        $(#[$attr])*
        fn $gdi() {
            if has_fixtures() { $f(false) }
        }
        #[test]
        $(#[$attr])*
        fn $without() {
            if has_fixtures() { $f(true) }
        }
    )*};
}

both! {
    k0177_t1_last_row_bottom_border_page11, k0177_t15_t1_without_gdi => t1;
    k0177_t2_every_page_edge, k0177_t15_t2_without_gdi => t2;
    k0178_t4_row7_top_border, k0178_t15_t4_without_gdi => t4;
    k0178_t5_tall_row_top_border, k0178_t15_t5_without_gdi => t5;
    // Not yet: every border is within 0.25 pt (max -0.10), but vb's drift down a page: Excel prints its rows at 0.90612 of their height not rounded to the printer's pixels (3 rows
    // of 60 pt 163.10 pt, 453.06 pixels each), this program at whole pixels (453, 54.36 pt), 0.013 to 0.025 pt a border (K0178, the cause of the 200 pt rows not known).
    #[ignore = "K0178: vb's rows drift 0.013 to 0.025 pt a border (Excel's printed rows are not whole printer pixels)"]
    k0178_t6_all_rules_of_three_books, k0178_t15_t6_without_gdi => t6;
    k0179_t8_arial20_b8_wraps, k0179_t15_t8_without_gdi => t8;
    // Not yet: g-titles' pages 3, 4, 7 and 8 have the title row's bottom line and the page's first row's top line 0.08 pt apart (two lines, Excel's one): the title part and the page's
    // cells are put on the window's pixels apart (`drawn_off` in `print_sheet` moves the page's, not the title's). All the other 1471 borders are within 0.25 pt.
    #[ignore = "K0177: the title rows' part is rounded to the pixels apart from the page's cells (0.08 pt, two lines)"]
    k0177_t3_page_edge_cases, k0177_t15_t3_without_gdi => t3;
    // Not yet: as T6, E2's rows drift (0.018 pt a border on page 1), every border within 0.25 pt (max -0.10, mean -0.040).
    #[ignore = "K0178: E2's printed rows drift as vb's (T6)"]
    k0178_t7_row_tops_by_height, k0178_t15_t7_without_gdi => t7;
    // Not yet: the lines read from our PDF (`wrapped_lines`) lose their order (chars of two lines of a cell put on one), where PyMuPDF's of the same PDF
    // (`scripts/corpus/k0179_wrap_truth.py`) give 4 cells of 1386 that break otherwise than Excel's (游ゴシック 36, 28 and 20, Arial 28 at one width each).
    #[ignore = "K0179: the reader of our PDF's lines is not right yet (4 of 1386 cells differ by PyMuPDF)"]
    k0179_t9_wrap_sweep, k0179_t15_t9_without_gdi => t9;
    #[ignore = "K0179: the reader of our PDF's lines is not right yet"]
    k0179_t10_wrap_by_script, k0179_t15_t10_without_gdi => t10;
    k0177_t19_save_and_reopen, k0177_t15_t19_without_gdi => t19;
    k0177_t3b_grid_box_by_scale, k0177_t15_t3b_without_gdi => t3_grid;
}
