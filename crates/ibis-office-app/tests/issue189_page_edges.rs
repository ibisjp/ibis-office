// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) ibis inc.
// Additional terms under AGPL-3.0 section 7(b): see NOTICE.
//! GitHub issue #189: the lines of a printed sheet on each page, where Excel 365 for Windows prints them (`test/fixtures/office-truth/189-custom-rows`, `excel-lines.tsv`).
//! `cr-0` to `cr-3`: 128 rows of 10 to 30 pt and 60 to 70 pt in quarters of a point (`heights.txt`), a thin box round each cell, under 4 Normal fonts (the rows' printed
//! pixels, `printed_row`); 6 pages each. `x-top`, `x-bot`: `cr-0` with only the cells' top (bottom) lines. `x-colbreak`: 8 columns and 10 rows broken after the 4th and 5th.
//! Each page has every line of Excel's (each place once, within 0.15 pt) and no other: its first row's line is centred on the page's edge as page 1's (not from the edge
//! down), each page starts at the same place whatever the rows before it took, a line on the edge between two pages is only on the page of its cell, and the lines on a
//! page's edges are drawn whole (half over the page), not cut at the cells. Printed by Excel for Windows' rules, which only a Windows PC has the metrics of (GDI).
#![cfg(windows)]
use ibis_office_pdf::ibis_pdf::scene::{DisplayCmd, PdfRect};
use std::path::Path;
use std::process::Command;

/// A page's lines: the tops of the horizontal ones and the lefts of the vertical ones (each place once), and the part of each that shows (`(drawn, shown)` thickness).
struct Page {
    across: Vec<f32>,
    down: Vec<f32>,
    cut: Vec<(PdfRect, f32)>,
}

fn pages(pdf: &Path) -> Vec<Page> {
    let mut doc = ibis_office_pdf::PdfViewerState::open(std::fs::read(pdf).unwrap()).expect("our PDF opens");
    let mut out = Vec::new();
    for page in 0..doc.page_count() {
        let scene = doc.page_scene(page).expect("the page reads");
        let (mut across, mut down, mut cut) = (Vec::new(), Vec::new(), Vec::new());
        let (mut clip, mut stack): (Option<PdfRect>, Vec<Option<PdfRect>>) = (None, Vec::new());
        for cmd in &scene.display_list {
            let rect = match cmd {
                DisplayCmd::SetClipRect(r) => {
                    clip = *r;
                    continue;
                }
                DisplayCmd::PushClip(r) => {
                    stack.push(clip);
                    clip = Some(match clip {
                        Some(c) => PdfRect { x0: c.x0.max(r.x0), y0: c.y0.max(r.y0), x1: c.x1.min(r.x1), y1: c.y1.min(r.y1) },
                        None => *r,
                    });
                    continue;
                }
                DisplayCmd::PopClip => {
                    clip = stack.pop().flatten();
                    continue;
                }
                DisplayCmd::DrawRect { rect, fill_rgba: Some(_) } => *rect,
                DisplayCmd::DrawPath { bounds, fill_rgba: Some(_), .. } => *bounds,
                _ => continue,
            };
            let (w, h) = (rect.x1 - rect.x0, rect.y1 - rect.y0);
            let horizontal = h < 2.0 && w > 5.0;
            if !horizontal && !(w < 2.0 && h > 5.0) {
                continue;
            }
            if horizontal { across.push(rect.y0) } else { down.push(rect.x0) }
            let shown = match clip {
                Some(c) if horizontal => rect.y1.min(c.y1) - rect.y0.max(c.y0),
                Some(c) => rect.x1.min(c.x1) - rect.x0.max(c.x0),
                None => if horizontal { h } else { w },
            };
            cut.push((rect, shown));
        }
        let once = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            v.dedup_by(|a, b| (*a - *b).abs() < 0.05);
            v
        };
        out.push(Page { across: once(across), down: once(down), cut });
    }
    out
}

#[test]
fn issue189_lines_of_each_page_are_where_excel_prints_them() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folder = root.join("test/fixtures/office-truth/189-custom-rows");
    let dir = root.join("target/issue189-page-edges");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let truth = std::fs::read_to_string(folder.join("excel-lines.tsv")).unwrap();
    let mut excel: Vec<(String, usize, String, Vec<f32>)> = Vec::new();
    for line in truth.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let at = f.get(3).map_or(Vec::new(), |p| p.split(',').filter(|s| !s.is_empty()).map(|s| s.parse().unwrap()).collect());
        excel.push((f[0].to_string(), f[1].parse().unwrap(), f[2].to_string(), at));
    }
    let mut wrong = Vec::new();
    let mut names: Vec<&str> = excel.iter().map(|e| e.0.as_str()).collect();
    names.dedup();
    for name in names {
        let done = Command::new(env!("CARGO_BIN_EXE_ibisOffice")).args(["--export", "pdf", "--out-dir"]).arg(&dir).arg(folder.join(format!("{name}.xlsx"))).output().expect("the app runs");
        assert!(done.status.success(), "{:?}", String::from_utf8_lossy(&done.stderr));
        let ours = pages(&dir.join(format!("{name}.pdf")));
        let theirs: Vec<_> = excel.iter().filter(|e| e.0 == name).collect();
        let page_count = theirs.iter().map(|e| e.1).max().unwrap_or(0);
        if ours.len() != page_count {
            wrong.push(format!("{name}: {} pages, Excel's {page_count}", ours.len()));
            continue;
        }
        for (_, page, axis, want) in theirs {
            let p = &ours[page - 1];
            let got = if axis == "h" { &p.across } else { &p.down };
            let far = got.len() != want.len() || got.iter().zip(want).any(|(a, b)| (a - b).abs() > 0.15);
            if far {
                wrong.push(format!("{name} page {page} {axis}: {got:?}, Excel's {want:?}"));
            }
        }
        for (i, p) in ours.iter().enumerate() {
            for (rect, shown) in &p.cut {
                let drawn = (rect.y1 - rect.y0).min(rect.x1 - rect.x0);
                if *shown < drawn - 0.01 {
                    wrong.push(format!("{name} page {}: the line at ({:.2}, {:.2}) shows {shown:.2} of its {drawn:.2} pt", i + 1, rect.x0, rect.y0));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} differences from Excel's PDFs:\n{}", wrong.len(), wrong.join("\n"));
}
