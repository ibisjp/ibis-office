// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #305, T20 (`tasks/doc/test-design/issue-305.md`): 3 lines of 游明朝 and of Calibri 11 pt in cells of one row of 120 pt, aligned to the top, the middle, the bottom and justified
//! (`test/fixtures/issue305/line-pitch-holdout.xlsx`, ids 217 to 224). Excel 365's PDF puts each cell's first baseline this far under the top-aligned cell's of the same font: 游明朝 26.40 (middle),
//! 52.83 (bottom), 0 with lines 45.08 apart (justified); Calibri 32.52, 63.15 (the row's bottom-aligned cells share the 游明朝 one's last baseline), 0 with lines 47.12 apart. Printed by
//! Excel for Windows' rules, which only a Windows PC has the metrics of (GDI).
#![cfg(windows)]
use std::path::Path;
use std::process::Command;

/// The top of the box of the first character of each line `NNN-LL` of the PDF, by `NNN`, in page points.
fn line_tops(pdf: &Path) -> std::collections::HashMap<u32, Vec<f32>> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    let mut out: std::collections::HashMap<u32, Vec<(usize, u32, f32)>> = Default::default();
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        // A character drawn twice where it is (a bold face made from the regular one) is read once.
        let all = &scene.text_index.chars;
        let mut chars: Vec<_> = all
            .iter()
            .enumerate()
            .filter(|&(k, c)| k == 0 || !(all[k - 1].ch == c.ch && (all[k - 1].rect_pt.x0 - c.rect_pt.x0).abs() < 1.0 && (all[k - 1].rect_pt.y0 - c.rect_pt.y0).abs() < 1.0))
            .map(|(_, c)| c)
            .collect();
        // Read as the page shows them: by line (the tops within a quarter of a point), left to right. (The PDF's order runs a cell's line on into the next cell's at the
        // same height once the cells' lines share a height; a label is 6 characters side by side on one line.)
        chars.sort_by(|a, b| ((a.rect_pt.y0 * 4.0).round()).total_cmp(&(b.rect_pt.y0 * 4.0).round()).then(a.rect_pt.x0.total_cmp(&b.rect_pt.x0)));
        let side_by_side = |w: &[&ibis_office_pdf::ibis_pdf::scene::CharBox]| w.windows(2).all(|p| (p[1].rect_pt.y0 - p[0].rect_pt.y0).abs() < 0.5 && p[1].rect_pt.x0 > p[0].rect_pt.x0 && p[1].rect_pt.x0 - p[0].rect_pt.x1 < 2.0);
        for i in 0..chars.len().saturating_sub(5) {
            let label: String = chars[i..i + 6].iter().map(|c| c.ch).collect();
            let b = label.as_bytes();
            let starts = i == 0 || !chars[i - 1].ch.is_ascii_digit() || !side_by_side(&chars[i - 1..i + 1]);
            if b.len() == 6 && b[3] == b'-' && b.iter().enumerate().all(|(k, c)| k == 3 || c.is_ascii_digit()) && starts && side_by_side(&chars[i..i + 6]) {
                let (id, line) = (label[..3].parse().unwrap(), label[4..].parse().unwrap());
                out.entry(id).or_default().push((page, line, chars[i].rect_pt.y0.min(chars[i].rect_pt.y1)));
            }
        }
    }
    // A cell's lines are read on the page that has most of them: the text of a cell just past a page's last row is drawn on that page too and cut away by its clip
    // (pymupdf does not read it), and this reader does not look at the clips.
    out.into_iter()
        .map(|(id, v)| {
            let page = v.iter().map(|p| p.0).max_by_key(|&pg| (v.iter().filter(|p| p.0 == pg).count(), std::cmp::Reverse(pg))).unwrap_or(0);
            let mut v: Vec<(u32, f32)> = v.into_iter().filter(|p| p.0 == page).map(|p| (p.1, p.2)).collect();
            v.sort_by_key(|p| p.0);
            (id, v.into_iter().map(|p| p.1).collect())
        })
        .collect()
}

#[test]
fn issue305_t20_vertical_alignment_pdf() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue305-t20");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(root.join("test/fixtures/issue305/line-pitch-holdout.xlsx")).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    let tops = line_tops(&dir.join("line-pitch-holdout.pdf"));
    // (top-aligned id, [(id, Excel's first baseline under the top-aligned one's, Excel's pitch where justified)])
    let cases = [(217, [(218, 26.40, None), (219, 52.83, None), (220, 0.0, Some(45.08))]), (221, [(222, 32.52, None), (223, 63.15, None), (224, 0.0, Some(47.12))])];
    let mut report = Vec::new();
    for (top_id, others) in cases {
        let first = tops[&top_id][0];
        for (id, excel, pitch) in others {
            let lines = &tops[&id];
            assert_eq!(lines.len(), 3, "{id}: 3 lines");
            let ours = lines[0] - first;
            report.push(format!("{id}: {ours:.2} (Excel {excel:.2})"));
            assert!((ours - excel).abs() <= 0.25, "{id}: the first baseline is {ours:.2} under the top-aligned cell's, Excel's {excel:.2}; {report:?}");
            if let Some(p) = pitch {
                let ours = (lines[2] - lines[0]) / 2.0;
                assert!((ours - p).abs() <= 0.25, "{id}: justified lines {ours:.2} apart, Excel's {p:.2}");
            }
        }
    }
}

fn export_pdf(file: &Path, dir: &Path) -> std::path::PathBuf {
    let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(dir).arg(file).output().expect("the app runs");
    assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
    dir.join(format!("{}.pdf", file.file_stem().unwrap().to_string_lossy()))
}

/// T17: `line-pitch-matrix.xlsx` saved by this program and opened again prints its 6 lines of each of the 148 cells as far apart as before and as Excel's PDF
/// (`tasks/doc/test-design/issue-305-excel.tsv`, within 0.25 pt): the save keeps the typefaces, sizes and bold.
#[test]
fn issue305_t17_save_reopen_keeps_pitch() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue305-t17");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("saved")).unwrap();
    let original = root.join("test/fixtures/issue305/line-pitch-matrix.xlsx");
    let opened = ibis_formats::open(std::fs::read(&original).unwrap()).unwrap();
    let saved = opened.source.save(&opened.presentation, ibis_formats::SaveOptions::default()).unwrap();
    let resaved = dir.join("saved/line-pitch-matrix.xlsx");
    std::fs::write(&resaved, saved).unwrap();
    let before = line_tops(&export_pdf(&original, &dir));
    let after = line_tops(&export_pdf(&resaved, &dir.join("saved")));
    let excel: std::collections::HashMap<u32, f32> = std::fs::read_to_string(root.join("tasks/doc/test-design/issue-305-excel.tsv"))
        .unwrap()
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Some((f.first()?.parse().ok()?, f.get(6)?.parse().ok()?))
        })
        .collect();
    let pitch = |v: &Vec<f32>| (v[v.len() - 1] - v[0]) / (v.len() - 1) as f32;
    let mut checked = 0;
    for (id, lines) in &before {
        let Some(&e) = excel.get(id) else { continue };
        if lines.len() != 6 {
            continue;
        }
        let (b, a) = (pitch(lines), pitch(&after[id]));
        assert!((a - b).abs() <= 0.01, "{id}: {a:.3} after the save, {b:.3} before");
        assert!((a - e).abs() <= 0.25, "{id}: {a:.3}, Excel's {e:.3}");
        checked += 1;
    }
    // The cells of 6 lines (ids 1 to 148; 149 to 154 wrap by the width); this reader of the PDF's characters does not find 游ゴシック 36 pt's labels (id 12), which pymupdf reads.
    let mut missed: Vec<(u32, usize)> = (1..=148).filter(|id| before.get(id).is_none_or(|l| l.len() != 6)).map(|id| (id, before.get(&id).map_or(0, Vec::len))).collect();
    missed.sort();
    assert!(checked >= 147, "{checked} of the 148 cells of 6 lines read; (id, lines read) of the others: {missed:?}");
}

/// The submitter's `pitch-sizes.xlsx` (GitHub issue #305, the comment of 12-02; `test/fixtures/issue305/pitch-sizes.xlsx`): 19 columns of 10 wrapped lines `01` to `10`, メイリオ and Meiryo UI 11 pt,
/// 游明朝, メイリオ, Calibri and ＭＳ 明朝 at 9, 11, 14 and 20 pt, 游ゴシック at 11 and 20 pt. Each column's pitch (line 01 to line 10 over 9) is Excel 365's within 0.25 pt
/// (`test/fixtures/office-truth/2026-12-07-305-pitch-sizes.tsv`): the pitch is the font's printed standard row at its size, not a factor of the size (0.8.10 gave メイリオ 11 pt 15.18 for 18.24
/// and 游明朝 20 pt 25.79 for 32.88).
#[test]
fn issue305_pitch_by_typeface_and_size_pdf() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = root.join("target/issue305-pitch-sizes");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let pdf = export_pdf(&root.join("test/fixtures/issue305/pitch-sizes.xlsx"), &dir);
    let truth = std::fs::read_to_string(root.join("test/fixtures/office-truth/2026-12-07-305-pitch-sizes.tsv")).unwrap();
    let excel: Vec<(String, f32)> = truth
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("font\t"))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (format!("{} {}", f[0], f[3]), f[4].parse().unwrap())
        })
        .collect();
    // The tops of the lines 01 and 10 of each column, the columns in the order of the pages and then from the left.
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(&pdf).unwrap()).expect("our PDF opens");
    let mut pitches = Vec::new();
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        let chars = &scene.text_index.chars;
        let mut columns: Vec<(f32, Option<f32>, Option<f32>)> = Vec::new();
        for i in 0..chars.len().saturating_sub(2) {
            let (a, b, c) = (chars[i].ch, chars[i + 1].ch, chars[i + 2].ch);
            let first = matches!((a, b), ('0', '1') | ('1', '0')) && c == ' ' && (i == 0 || !chars[i - 1].ch.is_ascii_digit());
            if !first {
                continue;
            }
            let (x, top) = (chars[i].rect_pt.x0.min(chars[i].rect_pt.x1), chars[i].rect_pt.y0.min(chars[i].rect_pt.y1));
            let at = match columns.iter().position(|col| (col.0 - x).abs() < 2.0) {
                Some(at) => at,
                None => {
                    columns.push((x, None, None));
                    columns.len() - 1
                }
            };
            if a == '0' { columns[at].1 = Some(top) } else { columns[at].2 = Some(top) }
        }
        columns.sort_by(|p, q| p.0.total_cmp(&q.0));
        pitches.extend(columns.into_iter().filter_map(|(_, one, ten)| Some((ten? - one?) / 9.0)));
    }
    assert_eq!(pitches.len(), excel.len(), "19 columns: {pitches:?}");
    let report: Vec<String> = excel.iter().zip(&pitches).map(|((name, e), ours)| format!("{name}: {ours:.2} (Excel {e:.2})")).collect();
    for ((name, e), ours) in excel.iter().zip(&pitches) {
        assert!((ours - e).abs() <= 0.25, "{name} pt: {ours:.2} against Excel's {e:.2}; {report:#?}");
    }
}
